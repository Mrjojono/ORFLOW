//! What this computer can use: services that give models, and their keys.
//!
//! All of it belongs to the computer, never to a project: a pipeline that was downloaded can
//! name a service, but cannot say where it is, so it cannot send a key elsewhere. Keys are in
//! the system keychain, the rest in `providers.json`.

pub mod chat;

use crate::runtimes;
use crate::secrets::{blocking, unavailable};
use anthropic::error::RequestError;
use anthropic::types::models::ModelListParams;
use anthropic::{CallError, Client, ClientBuilder};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The service that needs no address. Steps use it when their model names no other one.
pub const CLAUDE: &str = "claude";
pub const NO_ACCESS: &str = "No access to the Claude API. Save a key in Integrations, or sign in on this computer with: ant auth login";
/// Longest time to list models.
const PATIENCE: Duration = Duration::from_secs(20);

/// A service that speaks the protocol most others took from OpenAI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Service {
    /// Pipelines refer to it: it survives a change of name.
    id: String,
    name: String,
    /// What comes before `/models` and `/chat/completions`.
    address: String,
    /// It has one, in the keychain.
    #[serde(default)]
    key: bool,
    /// Those it had when it was last tested.
    #[serde(default)]
    models: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// The Claude API has a key for all the projects.
    #[serde(default)]
    claude_key: bool,
    #[serde(default)]
    services: Vec<Service>,
    /// What the user turned off, agents included.
    #[serde(default)]
    off: BTreeSet<String>,
}

/// A service, for the interface.
#[derive(Debug, Serialize)]
pub struct View {
    pub id: String,
    pub name: String,
    /// None: the Claude API, whose address is known.
    pub address: Option<String>,
    pub has_key: bool,
    /// Its key goes through the network without being encrypted.
    pub exposed: bool,
    pub on: bool,
    pub models: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct AgentView {
    #[serde(flatten)]
    pub about: runtimes::About,
    pub on: bool,
}

/// What the user typed about a service.
#[derive(Debug, Default, Deserialize)]
pub struct Draft {
    /// None: a new one.
    pub id: Option<String>,
    pub name: String,
    pub address: String,
    /// None: as it is. Empty: no key any more.
    pub key: Option<String>,
}

/// Where keys are kept. Each one under the service and the server it was given for: whatever
/// happens to `providers.json`, it cannot be sent to another one.
pub trait Keys: Send + Sync {
    fn read(&self, id: &str) -> Result<String, String>;
    fn write(&self, id: &str, key: &str) -> Result<(), String>;
    fn remove(&self, id: &str) -> Result<(), String>;
}

/// The keychain of the system.
struct Keychain;

impl Keychain {
    fn entry(id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("agentflow", &format!("provider:{}", id)).map_err(unavailable)
    }
}

impl Keys for Keychain {
    fn read(&self, id: &str) -> Result<String, String> {
        Self::entry(id)?.get_password().map_err(unavailable)
    }

    fn write(&self, id: &str, key: &str) -> Result<(), String> {
        Self::entry(id)?.set_password(key).map_err(unavailable)?;
        // Do not announce what has not been verified.
        let kept = self.read(id)? == key;
        kept.then_some(()).ok_or_else(|| "the system keychain did not keep the key".into())
    }

    fn remove(&self, id: &str) -> Result<(), String> {
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(unavailable(e)),
        }
    }
}

/// A service ready to be asked.
pub struct Access {
    pub name: String,
    pub address: String,
    pub key: Option<String>,
}

#[derive(Clone)]
pub struct Providers {
    /// None: nothing is kept.
    file: Option<PathBuf>,
    keys: Arc<dyn Keys>,
    /// One change at a time.
    writing: Arc<Mutex<()>>,
}

impl Default for Providers {
    fn default() -> Self {
        Self { file: None, keys: Arc::new(Keychain), writing: Default::default() }
    }
}

impl Providers {
    pub fn new(folder: PathBuf) -> Self {
        Self { file: Some(folder.join("providers.json")), ..Default::default() }
    }

    fn read(&self) -> Result<Saved, String> {
        let Some(file) = &self.file else { return Ok(Saved::default()) };
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Saved::default()),
            Err(e) => return Err(format!("{} cannot be read: {}", file.display(), e)),
        };
        serde_json::from_str(&text).map_err(|e| format!("{} is damaged: {}. Correct it, or remove it to start again", file.display(), e))
    }

    /// A file that cannot be read is never replaced.
    fn change<T>(&self, change: impl FnOnce(&mut Saved) -> Result<T, String>) -> Result<T, String> {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        self.change_now(change)
    }

    fn change_now<T>(&self, change: impl FnOnce(&mut Saved) -> Result<T, String>) -> Result<T, String> {
        let mut saved = self.read()?;
        let done = change(&mut saved)?;
        let file = self.file.as_ref().ok_or("Nothing can be kept on this computer")?;
        let text = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
        crate::files::write_atomic(file, text).map_err(|e| format!("The services were not saved: {}", e))?;
        Ok(done)
    }

    /// The Claude API first.
    pub fn list(&self) -> Result<Vec<View>, String> {
        let Saved { claude_key, services, off } = self.read()?;
        let claude = View {
            id: CLAUDE.into(), name: "Claude API".into(), address: None, has_key: claude_key, exposed: false, on: !off.contains(CLAUDE), models: Vec::new(),
        };
        let others = services.into_iter().map(|s| View {
            exposed: s.key && is_exposed(&s.address),
            on: !off.contains(&s.id),
            id: s.id, name: s.name, address: Some(s.address), has_key: s.key, models: s.models,
        });
        Ok(std::iter::once(claude).chain(others).collect())
    }

    /// The programs that do the work of AI steps.
    pub fn agents(&self) -> Result<Vec<AgentView>, String> {
        let off = self.read()?.off;
        Ok(runtimes::about().into_iter().map(|about| AgentView { on: !off.contains(about.id), about }).collect())
    }

    /// Is this agent, or this service, turned on?
    pub fn check_on(&self, id: &str, name: &str) -> Result<(), String> {
        let is_off = self.read()?.off.contains(id);
        (!is_off).then_some(()).ok_or_else(|| format!("{} is turned off on this computer. Turn it on in Integrations", name))
    }

    pub fn turn(&self, id: &str, on: bool) -> Result<(), String> {
        self.change(|saved| {
            if id != CLAUDE && runtimes::find(id).is_err() && !saved.services.iter().any(|s| s.id == id) {
                return Err("This service does not exist any more".into());
            }
            if on { saved.off.remove(id) } else { saved.off.insert(id.into()) };
            Ok(())
        })
    }

    /// Returns its id.
    pub async fn save(&self, draft: Draft) -> Result<String, String> {
        let own = self.clone();
        // The keychain can wait for the user to unlock it.
        blocking(move || own.save_now(draft)).await
    }

    fn save_now(&self, draft: Draft) -> Result<String, String> {
        let key = draft.key.as_deref().map(str::trim);
        if key.is_some_and(|k| k.contains(char::is_whitespace) || !k.is_ascii()) {
            return Err("This key cannot be right: a key has no space and no accent".into());
        }
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        // Keys that are used if it is saved, and only if it is not
        let (mut new, mut old) = (None, None);
        let done = self.change_now(|saved| {
            let has_key = |had: bool| key.map_or(had, |k| !k.is_empty());
            let keep = |id: &str| match key {
                None => Ok(()),
                Some("") => self.keys.remove(id),
                Some(key) => self.keys.write(id, key),
            }
            .map_err(|e| format!("The key was not saved: {}", e));
            if draft.id.as_deref() == Some(CLAUDE) {
                keep(CLAUDE)?;
                saved.claude_key = has_key(saved.claude_key);
                return Ok(CLAUDE.to_string());
            }
            let name = draft.name.trim();
            if name.is_empty() {
                return Err("Give it a name".into());
            }
            if saved.services.iter().any(|s| s.name.to_lowercase() == name.to_lowercase() && Some(&s.id) != draft.id.as_ref()) {
                return Err(format!("There is already a service called {}", name));
            }
            let address = address(&draft.address)?;
            let id = match draft.id {
                Some(id) => id,
                None => new_id(name, &saved.services),
            };
            let place = saved.services.iter().position(|s| s.id == id);
            let had = place.map(|i| &saved.services[i]);
            // A key was given for one server: never send it to another one.
            if had.is_some_and(|s| s.key && origin(&s.address) != origin(&address)) && key.is_none() {
                return Err("The address leads to another server: type the key again, or remove it".into());
            }
            let (entry, before) = (key_of(&id, &address), had.filter(|s| s.key).map(|s| key_of(&id, &s.address)));
            if key.is_some() && before.as_ref() != Some(&entry) {
                (new, old) = (Some(entry.clone()), before);
            }
            keep(&entry)?;
            let service = Service {
                name: name.into(),
                key: has_key(had.is_some_and(|s| s.key)),
                models: had.filter(|s| s.address == address).map(|s| s.models.clone()).unwrap_or_default(),
                address,
                id: id.clone(),
            };
            match place {
                Some(i) => saved.services[i] = service,
                None => saved.services.push(service),
            }
            Ok(id)
        });
        if let Some(unused) = if done.is_ok() { old } else { new } {
            if let Err(e) = self.keys.remove(&unused) {
                log::warn!("A key that is not used any more is still in the keychain: {}", e);
            }
        }
        done
    }

    /// With its key.
    pub async fn remove(&self, id: String) -> Result<(), String> {
        let own = self.clone();
        blocking(move || {
            own.change(|saved| {
                if let Some(service) = saved.services.iter().find(|s| s.id == id && s.key) {
                    own.keys.remove(&key_of(&id, &service.address)).map_err(|e| format!("Its key was not removed: {}", e))?;
                }
                saved.services.retain(|s| s.id != id);
                saved.off.remove(&id);
                Ok(())
            })
        })
        .await
    }

    /// A service to ask, if it is there and turned on.
    pub async fn open(&self, id: &str) -> Result<Access, String> {
        let service = self.read()?.services.into_iter().find(|s| s.id == id);
        let service = service.ok_or_else(|| format!("There is no service '{}' on this computer. Add it in Integrations", id))?;
        self.check_on(id, &service.name)?;
        self.access(service).await
    }

    async fn access(&self, service: Service) -> Result<Access, String> {
        let key = if service.key { Some(self.key(&key_of(&service.id, &service.address), &service.name).await?) } else { None };
        Ok(Access { name: service.name, address: service.address, key })
    }

    async fn key(&self, id: &str, name: &str) -> Result<String, String> {
        let (keys, id) = (self.keys.clone(), id.to_string());
        blocking(move || keys.read(&id)).await.map_err(|e| format!("The key of {} cannot be used: {}", name, e))
    }

    /// The Claude API with `key`, or the one of this computer, or what the SDK finds. Everything
    /// it says must go through the `Key` that comes with it.
    pub async fn claude(&self, key: Option<&str>) -> Result<(Client, Key), String> {
        self.check_on(CLAUDE, "The Claude API")?;
        self.claude_client(key).await
    }

    async fn claude_client(&self, key: Option<&str>) -> Result<(Client, Key), String> {
        let mut builder = ClientBuilder::from_env();
        let chosen = match key {
            Some(key) => Some(key.trim().to_string()),
            None if self.read()?.claude_key => Some(self.key(CLAUDE, "the Claude API").await?),
            None => None,
        };
        if let Some(key) = &chosen {
            builder = builder.api_key(key);
        }
        let client = builder.build().map_err(|e| format!("The Claude API cannot be used: {}", e))?;
        let known = || ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"].iter().find_map(|name| std::env::var(name).ok());
        Ok((client, Key(chosen.or_else(known))))
    }

    /// Ask a service which models it has: nothing is paid for. Works when it is turned off.
    pub async fn test(&self, id: &str) -> Result<Vec<String>, String> {
        if id == CLAUDE {
            let (client, key) = self.claude_client(None).await?;
            let asked = tokio::time::timeout(PATIENCE, async { client.models().list(ModelListParams::new()).await });
            let page = asked.await.map_err(|_| format!("No answer after {}s", PATIENCE.as_secs()))?;
            return page.map(|page| page.data.into_iter().map(|model| model.id).collect()).map_err(|e| key.hide(&explain(e)));
        }
        let service = self.read()?.services.into_iter().find(|s| s.id == id).ok_or("This service does not exist any more")?;
        let asked = service.address.clone();
        let models = chat::models(&self.access(service).await?, PATIENCE).await?;
        self.change(|saved| {
            // Unless it was changed meanwhile
            if let Some(service) = saved.services.iter_mut().find(|s| s.id == id && s.address == asked) {
                service.models = models.clone();
            }
            Ok(models)
        })
    }
}

/// The key a request was sent with: what answers can repeat it, above all a server put between
/// this computer and the Claude API.
pub struct Key(Option<String>);

impl Key {
    pub fn hide(&self, text: &str) -> String {
        match &self.0 {
            Some(key) if !key.trim().is_empty() => text.replace(key.trim(), "•••••"),
            _ => text.to_string(),
        }
    }
}

/// Why the Claude API did not answer.
pub fn explain(e: CallError) -> String {
    match &e {
        CallError::Request(RequestError::MissingCredentials { .. }) => NO_ACCESS.to_string(),
        e => format!("The Claude API refused or did not answer: {}", e),
    }
}

/// The service and the model of `service/model`. None: a model of Claude.
pub fn split(model: &str) -> Option<(&str, &str)> {
    model.trim().split_once('/')
}

fn address(typed: &str) -> Result<String, String> {
    let url = Url::parse(typed.trim()).ok().filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
    let mut url = url.ok_or("The address must start with https:// or http://, then the name of a server")?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Put the key in its own field, not in the address".into());
    }
    url.set_query(None);
    url.set_fragment(None);
    let text = url.as_str().trim_end_matches('/');
    // As copied from a documentation
    let text = ["/chat/completions", "/models"].iter().find_map(|end| text.strip_suffix(end)).unwrap_or(text);
    Ok(text.trim_end_matches('/').to_string())
}

fn origin(address: &str) -> Option<String> {
    Url::parse(address).ok().map(|url| url.origin().ascii_serialization())
}

/// Where the key of a service is kept.
fn key_of(id: &str, address: &str) -> String {
    format!("{}@{}", id, origin(address).unwrap_or_default())
}

/// Anyone on the way can read what is sent there.
fn is_exposed(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| {
        let server = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
        let is_local = server == "localhost" || server.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
        url.scheme() == "http" && !is_local
    })
}

/// Readable in a pipeline: the same service has the same id on another computer.
fn new_id(name: &str, others: &[Service]) -> String {
    use unicode_normalization::UnicodeNormalization;
    let plain: String = name.nfd().filter(|c| c.is_ascii()).collect::<String>().to_lowercase();
    let words: Vec<&str> = plain.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let base = if words.is_empty() { "service".to_string() } else { words.join("-") };
    let is_taken = |id: &str| id == CLAUDE || runtimes::find(id).is_ok() || others.iter().any(|s| s.id == id);
    let numbered = (2..).map(|n| format!("{}-{}", base, n));
    std::iter::once(base.clone()).chain(numbered).find(|id| !is_taken(id)).unwrap_or(base)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Keys in memory: tests never touch the keychain of the user.
    #[derive(Default)]
    pub struct Memory(pub Mutex<BTreeMap<String, String>>);

    impl Keys for Memory {
        fn read(&self, id: &str) -> Result<String, String> {
            self.0.lock().unwrap().get(id).cloned().ok_or_else(|| "it is not saved on this computer".into())
        }
        fn write(&self, id: &str, key: &str) -> Result<(), String> {
            self.0.lock().unwrap().insert(id.into(), key.into());
            Ok(())
        }
        fn remove(&self, id: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(id);
            Ok(())
        }
    }

    pub fn for_tests(folder: PathBuf) -> (Providers, Arc<Memory>) {
        let keys = Arc::new(Memory::default());
        (Providers { keys: keys.clone(), ..Providers::new(folder) }, keys)
    }

    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder() -> Folder {
        let path = std::env::temp_dir().join(format!("agentflow-providers-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn draft(id: Option<&str>, name: &str, address: &str, key: Option<&str>) -> Draft {
        Draft { id: id.map(Into::into), name: name.into(), address: address.into(), key: key.map(Into::into) }
    }

    #[tokio::test]
    async fn the_key_of_the_claude_api_is_never_shown() {
        let dir = folder();
        let (_, key) = for_tests(dir.0.clone()).0.claude(Some(" sk-ant-123456789 ")).await.unwrap();
        assert_eq!(key.hide("401: sk-ant-123456789 is refused"), "401: ••••• is refused");
        assert_eq!(Key(None).hide("401"), "401");
    }

    #[tokio::test]
    async fn a_service_is_kept_without_its_key() {
        let dir = folder();
        let (all, keys) = for_tests(dir.0.clone());
        let id = all.save(draft(None, " Modèles d'été ", "https://ai.example/v1/chat/completions?x=1", Some(" sk-123456 "))).await.unwrap();
        assert_eq!(id, "modeles-d-ete");
        let text = std::fs::read_to_string(dir.0.join("providers.json")).unwrap();
        assert!(!text.contains("sk-123456"), "{text}");
        let access = all.open(&id).await.unwrap();
        assert_eq!((access.name.as_str(), access.address.as_str(), access.key.as_deref()), ("Modèles d'été", "https://ai.example/v1", Some("sk-123456")));
        // The id stays when the name changes, and so does the key
        assert_eq!(all.save(draft(Some(&id), "Other", "https://ai.example/v2", None)).await.unwrap(), id);
        assert_eq!(all.open(&id).await.unwrap().key.as_deref(), Some("sk-123456"));
        all.remove(id.clone()).await.unwrap();
        assert!(keys.0.lock().unwrap().is_empty() && all.open(&id).await.is_err());
    }

    #[tokio::test]
    async fn a_key_never_follows_to_another_server() {
        let dir = folder();
        let (all, _) = for_tests(dir.0.clone());
        let id = all.save(draft(None, "A", "https://one.example/v1", Some("sk-123456"))).await.unwrap();
        for elsewhere in ["https://two.example/v1", "http://one.example/v1", "https://one.example:8443/v1"] {
            assert!(all.save(draft(Some(&id), "A", elsewhere, None)).await.unwrap_err().contains("another server"), "{elsewhere}");
        }
        assert_eq!(all.open(&id).await.unwrap().address, "https://one.example/v1");
        all.save(draft(Some(&id), "A", "https://two.example/v1", Some(""))).await.unwrap();
        assert_eq!(all.open(&id).await.unwrap().key, None);
    }

    /// The disk is full, or the folder is protected.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_change_that_is_not_saved_leaves_each_server_its_key() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder();
        let (all, keys) = for_tests(dir.0.clone());
        let id = all.save(draft(None, "A", "https://one.example/v1", Some("key-of-one"))).await.unwrap();
        let protect = |mode| std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(mode)).unwrap();
        protect(0o555);
        let moved = all.save(draft(Some(&id), "A", "https://two.example/v1", Some("key-of-two"))).await;
        let added = all.save(draft(None, "B", "https://three.example/v1", Some("key-of-three"))).await;
        protect(0o755);
        assert!(moved.is_err() && added.is_err());
        let now = all.open(&id).await.unwrap();
        assert_eq!((now.address.as_str(), now.key.as_deref()), ("https://one.example/v1", Some("key-of-one")));
        assert_eq!(keys.0.lock().unwrap().len(), 1, "a key that is not used is left behind");
        // Once it is saved, the key of the server that is left goes away
        all.save(draft(Some(&id), "A", "https://two.example/v1", Some("key-of-two"))).await.unwrap();
        assert_eq!(all.open(&id).await.unwrap().key.as_deref(), Some("key-of-two"));
        assert_eq!(keys.0.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn what_is_turned_off_says_so() {
        let dir = folder();
        let (all, _) = for_tests(dir.0.clone());
        let id = all.save(draft(None, "Local", "http://localhost:1/v1", None)).await.unwrap();
        for id in [id.as_str(), CLAUDE, runtimes::usual().id()] {
            all.turn(id, false).unwrap();
        }
        assert!(all.list().unwrap().iter().all(|s| !s.on) && !all.agents().unwrap()[0].on);
        assert!(all.open(&id).await.err().unwrap().contains("turned off"));
        assert!(all.claude(Some("k")).await.err().unwrap().contains("turned off"));
        all.turn(&id, true).unwrap();
        assert!(all.open(&id).await.is_ok() && all.turn("lost", false).is_err());
    }

    #[tokio::test]
    async fn a_damaged_file_is_never_replaced() {
        let dir = folder();
        let (all, _) = for_tests(dir.0.clone());
        std::fs::write(dir.0.join("providers.json"), "{oops").unwrap();
        assert!(all.list().unwrap_err().contains("damaged"));
        assert!(all.save(draft(None, "A", "http://localhost/v1", None)).await.is_err());
        assert_eq!(std::fs::read_to_string(dir.0.join("providers.json")).unwrap(), "{oops");
    }

    #[tokio::test]
    async fn names_and_addresses_are_checked() {
        let dir = folder();
        let (all, _) = for_tests(dir.0.clone());
        for (name, address, key) in [("", "http://a/v1", None), ("A", "a/v1", None), ("A", "file:///etc", None), ("A", "http://me:pass@a/v1", None), ("A", "http://a/v1", Some("two words"))] {
            assert!(all.save(draft(None, name, address, key)).await.is_err(), "{name} {address}");
        }
        assert_eq!(all.save(draft(None, "Claude", "http://a/v1", None)).await.unwrap(), "claude-2");
        assert!(all.save(draft(None, "claude", "http://b/v1", None)).await.unwrap_err().contains("already"));
        assert_eq!(all.save(draft(None, "日本", "http://b/v1", None)).await.unwrap(), "service");
        assert!(is_exposed("http://192.168.1.4/v1") && !is_exposed("http://127.0.0.1:1/v1") && !is_exposed("http://[::1]/v1") && !is_exposed("https://a/v1"));
        assert_eq!((split("claude-opus-5-6"), split("router/meta/llama")), (None, Some(("router", "meta/llama"))));
    }
}

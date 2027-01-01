//! Secrets of a project: values in the system keychain, names in `.claude/secrets.json`.
//!
//! Steps receive a secret in a variable of the environment, never in a command line, a
//! prompt, a log or the database.

use crate::projects;
use crate::text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Shorter values would hide half of the logs, or be left readable.
const MIN_LENGTH: usize = 6;
const HIDDEN: &str = "•••••";

#[derive(Debug, Serialize, Deserialize, Default)]
struct SecretsIndex {
    keys: Vec<String>,
}

fn index_path(project_path: &str) -> PathBuf {
    Path::new(project_path).join(".claude").join("secrets.json")
}

fn read_index(project_path: &str) -> SecretsIndex {
    let data = fs::read_to_string(index_path(project_path)).unwrap_or_default();
    let mut index: SecretsIndex = serde_json::from_str(&data).unwrap_or_default();
    index.keys.retain(|k| check_name(k).is_ok());
    index
}

fn write_index(project_path: &str, index: &SecretsIndex) -> Result<(), String> {
    let path = index_path(project_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {}", e))?;
    }
    let json = serde_json::to_string_pretty(index).map_err(|e| e.to_string())?;
    crate::files::write_atomic(&path, json).map_err(|e| format!("Failed to write the list of secrets: {}", e))
}

fn check_name(name: &str) -> Result<(), String> {
    let valid = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.is_empty();
    valid.then_some(()).ok_or_else(|| "A secret name only contains letters, digits and _".to_string())
}

fn entry(project_path: &str, key: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(&format!("agentflow:{}", project_path), key).map_err(unavailable)
}

pub(crate) fn unavailable(e: keyring::Error) -> String {
    match e {
        keyring::Error::NoEntry => "it is not saved on this computer".into(),
        e => format!("the system keychain did not answer ({}). Is it installed and unlocked?", e),
    }
}

fn store(project_path: &str, key: &str, value: &str) -> Result<(), String> {
    check_name(key)?;
    if value.len() < MIN_LENGTH {
        return Err(format!("A secret needs at least {} characters", MIN_LENGTH));
    }
    entry(project_path, key)?.set_password(value).map_err(unavailable)?;
    // Do not announce what has not been verified.
    let saved = entry(project_path, key)?.get_password().map_err(unavailable)?;
    if saved != value {
        return Err("the system keychain did not keep the value".into());
    }
    let mut index = read_index(project_path);
    if !index.keys.iter().any(|k| k == key) {
        index.keys.push(key.to_string());
        index.keys.sort();
    }
    write_index(project_path, &index)
}

fn remove(project_path: &str, key: &str) -> Result<(), String> {
    match entry(project_path, key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(unavailable(e)),
    }
    let mut index = read_index(project_path);
    index.keys.retain(|k| k != key);
    write_index(project_path, &index)
}

/// The keychain can wait for the user to unlock it: never on the thread of the window.
pub(crate) async fn blocking<T: Send + 'static>(task: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(task).await.map_err(|e| e.to_string())?
}

pub fn list_secrets(project_path: String) -> Result<Vec<String>, String> {
    projects::check(&project_path)?;
    Ok(read_index(&project_path).keys)
}

pub async fn set_secret(project_path: String, key: String, value: String) -> Result<(), String> {
    projects::check(&project_path)?;
    projects::inside(&project_path, &index_path(&project_path))?;
    blocking(move || store(&project_path, &key, &value).map_err(|e| format!("{} was not saved: {}", key, e))).await
}

pub async fn delete_secret(project_path: String, key: String) -> Result<(), String> {
    projects::check(&project_path)?;
    projects::inside(&project_path, &index_path(&project_path))?;
    blocking(move || remove(&project_path, &key).map_err(|e| format!("{} was not deleted: {}", key, e))).await
}

/// Secrets available to a run.
#[derive(Default)]
pub struct Secrets {
    values: BTreeMap<String, Result<String, String>>,
    /// Texts to hide, longest first.
    hidden: Vec<String>,
}

impl Secrets {
    pub fn new(values: BTreeMap<String, Result<String, String>>) -> Self {
        let mut hidden: Vec<String> = Vec::new();
        for value in values.values().flatten() {
            hidden.push(value.clone());
            // As it is written in an address, which a server may repeat.
            hidden.push(text::percent_encode(value));
            // Logs are cut in lines: a private key has to be recognised line by line.
            hidden.extend(value.lines().map(str::trim).filter(|l| l.len() >= MIN_LENGTH).map(str::to_string));
        }
        hidden.sort_by_key(|h| std::cmp::Reverse(h.len()));
        hidden.dedup();
        Self { values, hidden }
    }

    pub async fn load(project_path: String) -> Self {
        let read = blocking(move || {
            let keys = read_index(&project_path).keys;
            Ok(keys.into_iter().map(|key| {
                let value = entry(&project_path, &key).and_then(|e| e.get_password().map_err(unavailable));
                (key, value)
            }).collect())
        });
        Self::new(read.await.unwrap_or_default())
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.values.keys()
    }

    pub fn get(&self, name: &str) -> Result<&str, String> {
        match self.values.get(name) {
            Some(Ok(value)) => Ok(value),
            Some(Err(why)) => Err(format!("Secret {} cannot be used: {}", name, why)),
            None => Err(format!("Secret {} does not exist. Add it in the page of the project, or in the Variables panel", name)),
        }
    }

    pub fn hide(&self, text: &str) -> String {
        let mut text = text.to_string();
        for secret in &self.hidden {
            if text.contains(secret.as_str()) {
                text = text.replace(secret.as_str(), HIDDEN);
            }
        }
        text
    }
}

/// Names used in a text as `$secret.NAME` or `${secret.NAME}`.
pub fn used_in(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (i, mark) in text.match_indices("secret.") {
        if text[..i].ends_with('$') || text[..i].ends_with("${") {
            let after = &text[i + mark.len()..];
            let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(after.len());
            if end > 0 && !names.iter().any(|n| n == &after[..end]) {
                names.push(after[..end].to_string());
            }
        }
    }
    names
}

/// Variable of the environment that holds a secret.
pub fn var_of(name: &str) -> String {
    format!("AF_SECRET_{}", name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keyring library silently falls back to a store in memory when none is enabled.
    #[test]
    fn secrets_survive_the_app() {
        let kept = keyring::default::default_credential_builder().persistence();
        assert!(matches!(kept, keyring::credential::CredentialPersistence::UntilDelete), "secrets would be lost");
    }

    /// Uses the real keychain: only run in a temporary session, see `npm run test:keychain`.
    #[test]
    #[ignore]
    fn a_secret_is_saved_read_back_and_deleted() {
        let dir = std::env::temp_dir().join(format!("agentflow-secret-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let project = dir.to_string_lossy().to_string();
        store(&project, "TOKEN", "é very secret").unwrap();
        assert_eq!(entry(&project, "TOKEN").unwrap().get_password().unwrap(), "é very secret");
        assert_eq!(read_index(&project).keys, ["TOKEN"]);
        assert!(!fs::read_to_string(index_path(&project)).unwrap().contains("very"));
        assert!(store(&project, "B", "short").is_err() && store(&project, "A B", "long enough").is_err());
        remove(&project, "TOKEN").unwrap();
        assert!(entry(&project, "TOKEN").unwrap().get_password().is_err());
        assert!(read_index(&project).keys.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_line_of_a_secret_is_hidden() {
        let key = "-----BEGIN KEY-----\nabcdefgh\nij\n-----END KEY-----";
        let secrets = Secrets::new(BTreeMap::from([("K".into(), Ok(key.into())), ("T".into(), Ok("token-1".into()))]));
        assert_eq!(secrets.hide(&format!("a {key} b token-1")), format!("a {HIDDEN} b {HIDDEN}"));
        assert_eq!(secrets.hide("line: abcdefgh"), format!("line: {HIDDEN}"));
    }

    #[test]
    fn finds_the_secrets_of_a_text() {
        assert_eq!(used_in("a $secret.ONE ${secret.TWO} $secret.ONE secret.NO {output.secret.NO} $secret."), ["ONE", "TWO"]);
    }
}

//! What AI steps are told about a project: its instructions, its documents, its usual model.
//! Kept in `.claude/worknest.json`, with the project.

use crate::{files, projects};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// All the documents given whole to a model: more would be a mistake, and expensive.
const MAX_TEXT: u64 = 400_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    /// From the folder of the project, with `/`.
    pub path: String,
    /// When it is useful.
    pub about: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brief {
    pub instructions: String,
    pub documents: Vec<Document>,
    /// For AI steps, when neither they nor their pipeline choose one.
    pub model: Option<String>,
    /// What a newer version wrote: kept as it is.
    #[serde(flatten)]
    other: Map<String, Value>,
}

#[derive(Debug, Serialize)]
pub struct Shown {
    pub brief: Brief,
    /// Documents that are no longer there.
    pub missing: Vec<String>,
    /// Claude Code reads this one by itself.
    pub has_claude_md: bool,
}

/// How much of it a step receives.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum Share {
    Nothing,
    Instructions,
    All,
}

fn path_of(project_path: &str) -> PathBuf {
    let folder = Path::new(project_path).join(".claude");
    let (path, before) = (folder.join("worknest.json"), folder.join("agentflow.json"));
    // The app was called AgentFlow before: a project keeps the file it has
    if !path.exists() && before.exists() { before } else { path }
}

/// A project is not always trusted, and its documents are sent to a model: even a link must
/// not lead out of it.
fn locate(project_path: &str, path: &str) -> Result<(String, PathBuf), String> {
    let root = fs::canonicalize(project_path).map_err(|e| format!("{}: {}", project_path, e))?;
    let real = fs::canonicalize(root.join(path)).map_err(|_| format!("{} does not exist", path))?;
    let inside = real.strip_prefix(&root).map_err(|_| format!("{} is not in the project", path))?;
    if !real.is_file() {
        return Err(format!("{} is not a file", path));
    }
    Ok((inside.to_string_lossy().replace('\\', "/"), real))
}

pub fn read(project_path: &str) -> Result<Brief, String> {
    let path = path_of(project_path);
    projects::inside(project_path, &path)?;
    match fs::read_to_string(&path) {
        Ok(json) => serde_json::from_str(&json).map_err(|e| format!("What is said of the project, in {}, cannot be read: {}", path.display(), e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Brief::default()),
        Err(e) => Err(format!("{}: {}", path.display(), e)),
    }
}

pub fn show(project_path: &str) -> Result<Shown, String> {
    projects::check(project_path)?;
    let brief = read(project_path)?;
    let missing = brief.documents.iter().map(|d| &d.path).filter(|p| locate(project_path, p).is_err()).cloned().collect();
    Ok(Shown { brief, missing, has_claude_md: Path::new(project_path).join("CLAUDE.md").is_file() })
}

/// Documents can be given by their full path: they are written from the folder of the project.
pub fn save(project_path: &str, mut brief: Brief) -> Result<Shown, String> {
    projects::check(project_path)?;
    let path = path_of(project_path);
    projects::inside(project_path, &path)?;
    // One that went missing since must not prevent from changing the others.
    let known = read(project_path)?.documents;
    let mut documents: Vec<Document> = Vec::new();
    for mut document in brief.documents {
        if !known.iter().any(|k| k.path == document.path) {
            document.path = locate(project_path, &document.path)?.0;
        }
        if !documents.iter().any(|d| d.path == document.path) {
            documents.push(document);
        }
    }
    brief.documents = documents;
    brief.model = brief.model.filter(|m| !m.trim().is_empty());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&brief).map_err(|e| e.to_string())?;
    files::write_atomic(&path, json).map_err(|e| format!("What is said of the project was not saved: {}", e))?;
    show(project_path)
}

impl Brief {
    fn instructions(&self, share: Share) -> Option<&str> {
        Some(self.instructions.trim()).filter(|i| share >= Share::Instructions && !i.is_empty())
    }

    /// Instructions for a model that only sees what it is given.
    pub fn for_model(&self, share: Share) -> Option<String> {
        self.instructions(share).map(|i| format!("Instructions of the project this is for:\n{}", i))
    }

    /// For an agent, which opens files by itself. Comes after its task, which may start with a
    /// command of Claude Code.
    pub fn for_agent(&self, share: Share) -> String {
        let mut text = String::new();
        if let Some(instructions) = self.instructions(share) {
            text.push_str(&format!("\n\n--- Instructions of this project ---\n{}", instructions));
        }
        if share == Share::All && !self.documents.is_empty() {
            text.push_str("\n\n--- Documents of this project ---\nRead those that matter for your task:");
            for Document { path, about } in &self.documents {
                let about = about.trim();
                text.push_str(&format!("\n- {}{}{}", path, if about.is_empty() { "" } else { ": " }, about));
            }
        }
        text
    }

    /// The documents themselves, for a model that cannot open files.
    pub fn whole_documents(&self, project_path: &str, share: Share) -> Result<String, String> {
        let mut text = String::new();
        if share < Share::All {
            return Ok(text);
        }
        let mut room = MAX_TEXT;
        for document in &self.documents {
            let (path, real) = locate(project_path, &document.path)?;
            let size = fs::metadata(&real).map_err(|e| format!("{}: {}", path, e))?.len();
            room = room.checked_sub(size).ok_or_else(|| {
                format!("The documents of the project are too long to be given whole: {} is the one too many", path)
            })?;
            let content = fs::read_to_string(&real).map_err(|_| format!("{} is not a text: this step cannot read it", path))?;
            text.push_str(&format!("<document path=\"{}\">\n{}\n</document>\n\n", path, content.trim_end()));
        }
        Ok(text)
    }

    /// To tell what a step was given.
    pub fn summary(&self, share: Share) -> Option<String> {
        let documents = if share == Share::All { self.documents.len() } else { 0 };
        let documents = match documents {
            0 => None,
            1 => Some("one document".to_string()),
            n => Some(format!("{} documents", n)),
        };
        let parts: Vec<String> = self.instructions(share).map(|_| "instructions".to_string()).into_iter().chain(documents).collect();
        (!parts.is_empty()).then(|| format!("Given about the project: {}", parts.join(" and ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::Policy;

    struct Project(PathBuf);
    impl Project {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("agentflow-brief-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(root.join("project/docs")).unwrap();
            fs::write(root.join("private.md"), "private").unwrap();
            fs::write(root.join("project/docs/a.md"), "About A\n").unwrap();
            let project = Self(root);
            projects::open_for_tests(&project.path(), true, Policy::default());
            project
        }
        fn path(&self) -> String {
            self.0.join("project").to_string_lossy().to_string()
        }
    }
    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn with(paths: &[&str]) -> Brief {
        Brief {
            instructions: " Be brief. ".into(),
            documents: paths.iter().map(|p| Document { path: p.to_string(), about: "".into() }).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_project_keeps_the_file_named_before_worknest() {
        let (new, old) = (Project::new(), Project::new());
        let file = |p: &Project, name: &str| Path::new(&p.path()).join(".claude").join(name);
        fs::create_dir_all(file(&old, "")).unwrap();
        fs::write(file(&old, "agentflow.json"), r#"{"instructions":"From before"}"#).unwrap();
        assert_eq!(read(&old.path()).unwrap().instructions, "From before");
        save(&old.path(), with(&[])).unwrap();
        save(&new.path(), with(&[])).unwrap();
        assert!(fs::read_to_string(file(&old, "agentflow.json")).unwrap().contains("Be brief"));
        assert!(!file(&old, "worknest.json").exists());
        assert!(file(&new, "worknest.json").exists() && !file(&new, "agentflow.json").exists());
    }

    #[test]
    fn documents_are_kept_from_the_folder_of_the_project() {
        let project = Project::new();
        let path = project.path();
        let full = Path::new(&path).join("docs/a.md").to_string_lossy().to_string();
        let shown = save(&path, with(&[&full, "docs/a.md"])).unwrap();
        assert_eq!(shown.brief.documents, [Document { path: "docs/a.md".into(), about: "".into() }]);
        assert!(shown.missing.is_empty());
        for refused in ["../private.md", "/etc/passwd", "docs", "nothing.md", ""] {
            assert!(save(&path, with(&[refused])).is_err(), "{refused}");
        }
        fs::remove_file(&full).unwrap();
        let shown = save(&path, with(&["docs/a.md"])).unwrap();
        assert_eq!(shown.missing, ["docs/a.md"]);
        assert!(shown.brief.whole_documents(&path, Share::All).unwrap_err().contains("does not exist"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_cannot_bring_in_a_file_from_elsewhere() {
        let project = Project::new();
        std::os::unix::fs::symlink(project.0.join("private.md"), project.0.join("project/docs/b.md")).unwrap();
        assert!(save(&project.path(), with(&["docs/b.md"])).is_err());
        // Written by hand, or by whoever made the project
        assert!(with(&["docs/b.md"]).whole_documents(&project.path(), Share::All).is_err());
        assert!(with(&["../private.md"]).whole_documents(&project.path(), Share::All).is_err());
    }

    #[test]
    fn a_step_receives_what_it_asks_for() {
        let project = Project::new();
        let mut brief = with(&["docs/a.md"]);
        brief.documents[0].about = "the cart".into();
        assert_eq!(brief.for_agent(Share::Nothing), "");
        assert_eq!(brief.for_agent(Share::Instructions), "\n\n--- Instructions of this project ---\nBe brief.");
        assert!(brief.for_agent(Share::All).ends_with("\n- docs/a.md: the cart"));
        assert_eq!(brief.for_model(Share::Nothing), None);
        assert_eq!(brief.whole_documents(&project.path(), Share::Instructions).unwrap(), "");
        assert_eq!(brief.whole_documents(&project.path(), Share::All).unwrap(), "<document path=\"docs/a.md\">\nAbout A\n</document>\n\n");
        assert_eq!(brief.summary(Share::All).unwrap(), "Given about the project: instructions and one document");
        assert_eq!(Brief::default().summary(Share::All), None);
        fs::write(project.0.join("project/docs/a.md"), vec![b'a'; MAX_TEXT as usize + 1]).unwrap();
        assert!(brief.whole_documents(&project.path(), Share::All).unwrap_err().contains("too long"));
    }

    #[test]
    fn what_a_newer_version_wrote_is_kept() {
        let project = Project::new();
        fs::create_dir_all(project.0.join("project/.claude")).unwrap();
        fs::write(path_of(&project.path()), r#"{"instructions": "x", "later": {"a": 1}}"#).unwrap();
        let brief = show(&project.path()).unwrap().brief;
        save(&project.path(), Brief { instructions: "y".into(), ..brief }).unwrap();
        let written = fs::read_to_string(path_of(&project.path())).unwrap();
        assert!(written.contains("later") && written.contains("\"y\""), "{written}");
        fs::write(path_of(&project.path()), "{").unwrap();
        assert!(read(&project.path()).is_err() && save(&project.path(), Brief::default()).is_err(), "an unreadable file is not erased");
    }
}

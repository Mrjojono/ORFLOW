//! What is saved is what comes back, and nothing else is touched.
use super::*;

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("agentflow-save-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        projects::open_for_tests(&dir.to_string_lossy(), true, Default::default());
        Project(dir)
    }
    fn path(&self) -> String {
        self.0.to_string_lossy().to_string()
    }
    fn create(&self, name: &str) -> SavedPipeline {
        save_pipeline(self.path(), pipeline(name, "first"), None).unwrap()
    }
    fn save(&self, p: &Pipeline, path: &str) -> Result<SavedPipeline, String> {
        save_pipeline(self.path(), p.clone(), Some(path.to_string()))
    }
    fn names(&self) -> Vec<String> {
        list_pipelines(self.path()).unwrap().into_iter().map(|p| p.name).collect()
    }
    fn agents(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(agents_dir(&self.path()))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pipeline(name: &str, instructions: &str) -> Pipeline {
    serde_json::from_value(serde_json::json!({
        "name": name, "edges": [], "variables": { "b": "2", "a": "é" },
        "nodes": [{ "id": "n1", "name": "Étape 🚀", "type": "shell",
                    "instructions": instructions, "position": { "x": 1.5, "y": -2.0 } }]
    }))
    .unwrap()
}

fn instructions(path: &str) -> String {
    read_pipeline(path.to_string()).unwrap().nodes[0].instructions.clone()
}

#[test]
fn edits_survive_a_save_whatever_the_name() {
    let long = "très long ".repeat(60);
    for name in ["deploy", "Déploiement été", "🚀🚀", "日本語", "a/b\\c:d", "../../evil", long.trim()] {
        let project = Project::new();
        let mut saved = project.create(name);
        saved.pipeline.nodes[0].instructions = "écrit 🎉".into();
        let again = project.save(&saved.pipeline, &saved.path).unwrap();

        assert_eq!(again.path, saved.path, "{name}: an edit must not move the file");
        assert_eq!(again.pipeline.id, saved.pipeline.id);
        let back = read_pipeline(again.path).unwrap();
        assert_eq!(
            serde_json::to_value(&back).unwrap(),
            serde_json::to_value(&saved.pipeline).unwrap(),
            "{name}"
        );
        assert_eq!(project.names(), [name]);
    }
}

#[test]
fn renaming_keeps_edits_and_identity() {
    let project = Project::new();
    let mut p = project.create("Déploiement");
    p.pipeline.name = "Mise en prod".into();
    p.pipeline.nodes[0].instructions = "NEW".into();
    let renamed = project.save(&p.pipeline, &p.path).unwrap();

    assert_eq!(renamed.pipeline.id, p.pipeline.id);
    assert_eq!(instructions(&renamed.path), "NEW");
    assert!(!Path::new(&p.path).exists());
    assert_eq!(project.names(), ["Mise en prod"]);
    assert_eq!(project.agents(), ["_pipeline--Mise-en-prod.md"]);
}

#[test]
fn changing_only_the_letter_case_keeps_the_pipeline() {
    let project = Project::new();
    let mut p = project.create("deploy");
    p.pipeline.name = "Deploy".into();
    let renamed = project.save(&p.pipeline, &p.path).unwrap();
    assert_eq!(project.names(), ["Deploy"]);
    assert_eq!(instructions(&renamed.path), "first");
}

#[test]
fn two_names_never_share_a_file() {
    let project = Project::new();
    let paths = ["a b", "a.b", "A B"].map(|n| project.create(n).path);
    assert_eq!(project.names().len(), 3);
    assert!(paths[0] != paths[1] && paths[1] != paths[2]);
    assert_eq!(load_called(&project.path(), "a.b").unwrap().name, "a.b");
    assert_eq!(safe_name_of(&project.path(), "a.b"), "a-b-2");
}

#[test]
fn a_new_pipeline_never_replaces_one_with_the_same_name() {
    let project = Project::new();
    let first = project.create("deploy");
    let second = save_pipeline(project.path(), first.pipeline.clone(), None).unwrap();
    assert_eq!(second.pipeline.name, "deploy (2)");
    assert_ne!(second.pipeline.id, first.pipeline.id);
    assert_ne!(second.path, first.path);
}

#[test]
fn renaming_onto_another_pipeline_is_refused() {
    let project = Project::new();
    project.create("a");
    let mut b = project.create("b");
    b.pipeline.name = "a".into();
    assert!(project.save(&b.pipeline, &b.path).unwrap_err().contains("already named"));
    assert_eq!(project.names(), ["a", "b"]);
}

#[test]
fn a_pipeline_is_never_written_into_another_project() {
    let (a, b) = (Project::new(), Project::new());
    let p = a.create("deploy");
    assert!(b.save(&p.pipeline, &p.path).is_err());
    assert!(delete_pipeline(b.path(), p.path.clone()).is_err());
    assert!(b.names().is_empty());
    assert_eq!(a.names(), ["deploy"]);
}

fn backed_up(path: &Path) -> String {
    let pipeline: Pipeline = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    pipeline.nodes[0].instructions.clone()
}

#[test]
fn the_previous_version_is_kept() {
    let project = Project::new();
    let mut p = project.create("deploy");
    p.pipeline.nodes[0].instructions = "second".into();
    project.save(&p.pipeline, &p.path).unwrap();
    let copy = files::backup_path(Path::new(&p.path)).unwrap();
    assert_eq!(backed_up(&copy), "first");

    delete_pipeline(project.path(), p.path.clone()).unwrap();
    assert_eq!(backed_up(&copy), "second");
    assert!(project.names().is_empty() && project.agents().is_empty());

    // A damaged file says where to find that version, and hides nothing else.
    project.create("other");
    fs::write(&p.path, "{ truncated").unwrap();
    assert!(read_pipeline(p.path).unwrap_err().contains(".backup"));
    assert_eq!(project.names(), ["other"]);
}

#[test]
fn a_file_without_identity_gets_one_and_keeps_its_name() {
    let project = Project::new();
    let dir = pipelines_dir(&project.path());
    fs::create_dir_all(&dir).unwrap();
    // Written by an earlier version: file name and pipeline name may disagree.
    let path = dir.join("old-file.pipeline.json").to_string_lossy().to_string();
    fs::write(&path, r#"{"name":"Ancien","nodes":[],"edges":[]}"#).unwrap();
    let old = read_pipeline(path.clone()).unwrap();
    assert!(old.id.is_none());
    let saved = project.save(&old, &path).unwrap();
    assert_eq!(saved.path, path);
    assert!(saved.pipeline.id.is_some());
}

#[cfg(unix)]
#[test]
fn atomic_writes_leave_no_trace_and_respect_links() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new();
    let (real, link) = (project.0.join("real"), project.0.join("link"));
    fs::write(&real, "old").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();

    files::write_atomic(&link, "new").unwrap();
    assert_eq!(fs::read_to_string(&real).unwrap(), "new");
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::read_dir(&project.0).unwrap().count(), 2);

    assert!(files::write_atomic(&project.0.join("missing/x"), "new").is_err());
}

#[test]
fn saving_marks_the_file_as_following_the_current_rules() {
    let project = Project::new();
    assert_eq!(pipeline("old", "").format, 0);
    assert_eq!(read_pipeline(project.create("new").path).unwrap().format, formats::LATEST);
}

#[test]
fn saving_does_not_answer_for_the_user() {
    let project = Project::new();
    let path = project.create("old").path;
    let mut old = read_pipeline(path.clone()).unwrap();
    old.format = 0;
    old.edges.push(PipelineEdge { id: "e".into(), from: "n1".into(), to: "n1".into(), ..Default::default() });
    let saved = project.save(&old, &path).unwrap().pipeline;
    assert_eq!((saved.format, read_pipeline(path).unwrap().format), (0, 0));
}

#[test]
fn a_file_from_a_newer_version_is_never_overwritten() {
    let project = Project::new();
    let path = project.create("future").path;
    let text = fs::read_to_string(&path).unwrap().replacen(&format!("\"format\": {}", formats::LATEST), "\"format\": 99,\n  \"new_thing\": true", 1);
    fs::write(&path, &text).unwrap();
    let opened = read_pipeline(path.clone()).unwrap();
    assert!(project.save(&opened, &path).unwrap_err().contains("newer version"));
    assert!(write_outside(&project.0.join("copy.json"), &opened).unwrap_err().contains("newer version"));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

fn calling(name: &str, reference: &str) -> Pipeline {
    let mut caller = pipeline(name, "");
    caller.nodes[0].node_type = "sub-pipeline".into();
    caller.nodes[0].pipeline_ref = Some(reference.into());
    caller
}

#[test]
fn renaming_a_pipeline_does_not_break_those_that_call_it() {
    let project = Project::new();
    let mut target = project.create("Déploiement");
    let id = target.pipeline.id.clone().unwrap();
    let saved = save_pipeline(project.path(), calling("by id", "Déploiement"), None).unwrap();
    assert_eq!(saved.pipeline.nodes[0].pipeline_ref.as_ref(), Some(&id));
    // As an older version left it, with something this version does not know
    let old = pipelines_dir(&project.path()).join("old.pipeline.json");
    let mut content = serde_json::json!(calling("by name", "Déploiement"));
    content["unknown"] = "kept".into();
    fs::write(&old, content.to_string()).unwrap();

    target.pipeline.name = "Mise en prod".into();
    project.save(&target.pipeline, &target.path).unwrap();
    for path in [saved.path, old.to_string_lossy().into()] {
        let caller = read_pipeline(path).unwrap();
        let called = load_called(&project.path(), caller.nodes[0].pipeline_ref.as_deref().unwrap()).unwrap();
        assert_eq!(called.name, "Mise en prod", "called by {}", caller.name);
    }
    assert!(fs::read_to_string(&old).unwrap().contains("\"unknown\": \"kept\""));
}

#[test]
fn what_leaves_the_project_calls_by_name() {
    let project = Project::new();
    let target = project.create("Déploiement");
    let saved = save_pipeline(project.path(), calling("caller", "Déploiement"), None).unwrap();
    let exported = for_export(&project.path(), saved.pipeline.clone()).unwrap();
    assert_eq!(exported.nodes[0].pipeline_ref.as_deref(), Some("Déploiement"));
    let agent = fs::read_to_string(agents_dir(&project.path()).join("_pipeline--caller.md")).unwrap();
    assert!(agent.contains("**References pipeline**: Déploiement"));

    delete_pipeline(project.path(), target.path).unwrap();
    let reference = saved.pipeline.nodes[0].pipeline_ref.as_deref().unwrap();
    let refused = nodes::check(&saved.pipeline, &project.path()).unwrap_err();
    assert!(refused.contains("no longer exists"), "{refused}");
    assert_eq!(load_called(&project.path(), reference).map(drop).unwrap_err(), "The pipeline it calls no longer exists in this project");
}

#[test]
fn a_file_copied_by_hand_gets_its_own_identity() {
    let project = Project::new();
    let first = project.create("first");
    let id = first.pipeline.id.clone().unwrap();
    let copy = pipelines_dir(&project.path()).join("copy.pipeline.json");
    fs::copy(&first.path, &copy).unwrap();
    assert!(load_called(&project.path(), &id).unwrap_err().contains("copies of the same pipeline"));

    let mut second = read_pipeline(copy.to_string_lossy().into()).unwrap();
    second.name = "second".into();
    project.save(&second, &copy.to_string_lossy()).unwrap();
    assert_eq!(load_called(&project.path(), &id).unwrap().name, "first");
}

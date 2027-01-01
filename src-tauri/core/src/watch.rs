//! Which files of a project changed. The system only says that something happened in a folder:
//! what really changed is found by looking again.

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Each one costs the system something.
const MAX_FOLDERS: usize = 5_000;
const MAX_FILES: usize = 100_000;
/// Nothing for that long: whoever writes is done.
const QUIET: Duration = Duration::from_millis(800);
/// Someone who never stops writing is not waited for longer than that.
const PATIENCE: Duration = Duration::from_secs(10);
/// Never what the user works on, and often huge.
const NEVER: &[&str] = &[".git", "node_modules"];

/// Files that match, from the folder of the project, with what tells that they changed.
type Files = BTreeMap<String, (Option<SystemTime>, u64)>;

fn stamp(file: &ignore::DirEntry) -> (Option<SystemTime>, u64) {
    let about = file.metadata().ok();
    (about.as_ref().and_then(|m| m.modified().ok()), about.map_or(0, |m| m.len()))
}

struct Pattern {
    /// Folder to look in.
    base: PathBuf,
    /// How many folders deep. None: all.
    depth: Option<usize>,
    glob: Glob,
}

fn read(pattern: &str) -> Result<Pattern, String> {
    let pattern = pattern.replace('\\', "/");
    let pattern = pattern.trim_start_matches("./");
    let path = Path::new(pattern);
    if path.is_absolute() || path.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(format!("'{}' leads out of the project: write it from its folder", pattern));
    }
    let whole = if pattern.ends_with('/') { format!("{}**", pattern) } else { pattern.to_string() };
    let parts: Vec<&str> = whole.split('/').collect();
    // The last one is a file
    let fixed = parts[..parts.len() - 1].iter().take_while(|p| !p.contains(['*', '?', '[', '{'])).count();
    let depth = (!whole.contains("**")).then(|| parts.len() - fixed);
    let glob = globset::GlobBuilder::new(&whole).literal_separator(true).build().map_err(|e| format!("'{}': {}", pattern, e.kind()))?;
    Ok(Pattern { base: parts[..fixed].iter().collect(), depth, glob })
}

pub fn check(patterns: &[String]) -> Result<(), String> {
    patterns.iter().try_for_each(|p| read(p).map(drop))
}

/// Files that match now, and the folders where another one could appear.
fn look(project: &Path, patterns: &[String]) -> Result<(Files, BTreeSet<PathBuf>), String> {
    let (mut files, mut folders) = (Files::new(), BTreeSet::new());
    for pattern in patterns {
        let Pattern { base, depth, glob } = read(pattern)?;
        let set: GlobSet = GlobSetBuilder::new().add(glob).build().map_err(|e| e.to_string())?;
        let base = project.join(base);
        if !base.is_dir() {
            // To see it appear
            folders.extend(base.ancestors().take_while(|a| a.starts_with(project)).find(|a| a.is_dir()).map(Path::to_path_buf));
            continue;
        }
        // A folder named in the pattern is looked at, even if git ignores it
        let mut walk = WalkBuilder::new(&base);
        walk.require_git(false).max_depth(depth);
        walk.filter_entry(|e| e.depth() == 0 || !NEVER.iter().any(|name| e.file_name() == *name));
        for entry in walk.build().flatten() {
            let is_folder = entry.file_type().is_some_and(|t| t.is_dir());
            if is_folder {
                if depth.is_none_or(|d| entry.depth() < d) {
                    folders.insert(entry.into_path());
                }
            } else if let Ok(relative) = entry.path().strip_prefix(project) {
                if set.is_match(relative) {
                    files.insert(relative.to_string_lossy().replace('\\', "/"), stamp(&entry));
                }
            }
            if folders.len() > MAX_FOLDERS || files.len() > MAX_FILES {
                return Err("There are too many files to watch: choose a smaller folder".into());
            }
        }
    }
    Ok((files, folders))
}

/// When something first happened since the last look, and when it last did.
type Moved = Arc<Mutex<Option<(Instant, Instant)>>>;

pub struct Watch {
    project: PathBuf,
    patterns: Vec<String>,
    files: Files,
    folders: BTreeSet<PathBuf>,
    moved: Moved,
    system: RecommendedWatcher,
}

impl Watch {
    /// Slow in a large project: call it aside.
    pub fn new(project: &Path, patterns: &[String]) -> Result<Self, String> {
        // The system gives real paths
        let project = project.canonicalize().map_err(|e| e.to_string())?;
        let moved = Moved::default();
        let seen = moved.clone();
        let system = notify::recommended_watcher(move |event: notify::Result<Event>| {
            // An error may mean that events were lost: look again
            if event.is_ok_and(|e| matches!(e.kind, EventKind::Access(_))) {
                return;
            }
            let now = Instant::now();
            let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
            let first = seen.map_or(now, |(first, _)| first);
            *seen = Some((first, now));
        });
        let system = system.map_err(|e| e.to_string())?;
        let mut watch = Self { project, patterns: patterns.to_vec(), files: Files::new(), folders: BTreeSet::new(), moved, system };
        // Folders first: what changes while looking must be noticed
        watch.follow()?;
        watch.files = watch.follow()?;
        *watch.moved() = None;
        Ok(watch)
    }

    fn moved(&self) -> std::sync::MutexGuard<'_, Option<(Instant, Instant)>> {
        self.moved.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn follow(&mut self) -> Result<Files, String> {
        let (files, folders) = look(&self.project, &self.patterns)?;
        for folder in folders.difference(&self.folders) {
            if let Err(e) = self.system.watch(folder, RecursiveMode::NonRecursive) {
                // It may have been deleted meanwhile
                if folder.is_dir() {
                    return Err(format!("{} cannot be watched: {}", folder.display(), e));
                }
            }
        }
        for folder in self.folders.difference(&folders) {
            let _ = self.system.unwatch(folder);
        }
        self.folders = folders;
        Ok(files)
    }

    /// Did something happen, and is it over?
    pub fn is_ready(&self) -> bool {
        self.moved().is_some_and(|(first, last)| last.elapsed() >= QUIET || first.elapsed() >= PATIENCE)
    }

    /// Files created or changed since the last call. Slow in a large project: call it aside.
    pub fn changes(&mut self) -> Result<Vec<String>, String> {
        *self.moved() = None;
        let known = self.folders.clone();
        let mut files = self.follow()?;
        if !self.folders.is_subset(&known) {
            // Files may have been added to a new folder before it was watched
            files = self.follow()?;
        }
        let before = std::mem::replace(&mut self.files, files);
        Ok(self.files.iter().filter(|(path, stamp)| before.get(*path) != Some(stamp)).map(|(path, _)| path.clone()).collect())
    }
}

/// What changed in a project during a run, by it or not.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileChanges {
    pub created: Vec<String>,
    pub changed: Vec<String>,
    pub deleted: Vec<String>,
    /// How many others are not in these lists.
    pub more: usize,
}

/// More would not be read by anyone.
const MAX_TOLD: usize = 500;
/// A run must not wait longer than that for a large project to be read.
const MAX_LOOK: Duration = Duration::from_secs(3);

/// Every file of a project at one moment, without those that git ignores.
pub struct Picture(Files);

impl Picture {
    /// None: there are too many files, or they take too long to read. Call it aside.
    pub fn take(project: &Path) -> Option<Self> {
        let start = Instant::now();
        let mut files = Files::new();
        let mut walk = WalkBuilder::new(project);
        walk.require_git(false).hidden(false).filter_entry(|e| e.depth() == 0 || !NEVER.iter().any(|name| e.file_name() == *name));
        for entry in walk.build().flatten().filter(|e| e.file_type().is_some_and(|t| !t.is_dir())) {
            let Ok(path) = entry.path().strip_prefix(project) else { continue };
            files.insert(path.to_string_lossy().replace('\\', "/"), stamp(&entry));
            if files.len() > MAX_FILES || start.elapsed() > MAX_LOOK {
                return None;
            }
        }
        Some(Self(files))
    }

    pub fn changes_until(&self, later: &Self) -> FileChanges {
        let mut changes = FileChanges::default();
        for (path, stamp) in &later.0 {
            match self.0.get(path) {
                None => changes.created.push(path.clone()),
                Some(before) if before != stamp => changes.changed.push(path.clone()),
                _ => {}
            }
        }
        changes.deleted = self.0.keys().filter(|path| !later.0.contains_key(*path)).cloned().collect();
        let mut room = MAX_TOLD;
        for list in [&mut changes.changed, &mut changes.created, &mut changes.deleted] {
            changes.more += list.len().saturating_sub(room);
            list.truncate(room);
            room -= list.len();
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("agentflow-watch-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&dir).unwrap();
            Dir(dir.canonicalize().unwrap())
        }
        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fn matching(&self, pattern: &str) -> Vec<String> {
            look(&self.0, &[pattern.to_string()]).unwrap().0.into_keys().collect()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn patterns_choose_files_and_git_hides_some() {
        let dir = Dir::new();
        for file in ["a.ts", "a.md", "src/b.ts", "src/deep/c.ts", "node_modules/x/d.ts", "out/e.ts", "out/f.csv"] {
            dir.write(file, "");
        }
        dir.write(".gitignore", "out/\n");
        assert_eq!(dir.matching("*.ts"), ["a.ts"]);
        assert_eq!(dir.matching("**/*.ts"), ["a.ts", "src/b.ts", "src/deep/c.ts"]);
        assert_eq!(dir.matching("src/*.ts"), ["src/b.ts"]);
        assert_eq!(dir.matching("./src/"), ["src/b.ts", "src/deep/c.ts"]);
        assert_eq!(dir.matching("a.md"), ["a.md"]);
        assert_eq!(dir.matching("missing/*.ts"), Vec::<String>::new());
        // Asked for by its name
        assert_eq!(dir.matching("out/*.csv"), ["out/f.csv"]);
        for refused in ["/etc/*", "../x", "src/../../x", "[a"] {
            assert!(check(&[refused.to_string()]).is_err(), "{refused}");
        }
    }

    #[test]
    fn two_pictures_tell_what_changed() {
        let dir = Dir::new();
        for file in ["same.ts", "edited.ts", "gone.ts", ".github/ci.yml", "node_modules/x.js", "out/built.js"] {
            dir.write(file, "");
        }
        dir.write(".gitignore", "out/\n");
        let before = Picture::take(&dir.0).unwrap();
        for file in ["edited.ts", "new.ts", ".github/ci.yml", "node_modules/x.js", "out/built.js"] {
            dir.write(file, "longer");
        }
        fs::remove_file(dir.0.join("gone.ts")).unwrap();
        let changes = before.changes_until(&Picture::take(&dir.0).unwrap());
        assert_eq!((changes.created, changes.changed, changes.deleted, changes.more), (
            vec!["new.ts".into()], vec![".github/ci.yml".into(), "edited.ts".into()], vec!["gone.ts".into()], 0,
        ));
    }

    #[test]
    fn a_long_list_of_changes_is_cut_and_counted() {
        let many = |from, to| Picture((from..to).map(|i| (format!("{i:04}"), (None, 0))).collect());
        let changes = many(0, 300).changes_until(&many(300, 1000));
        assert_eq!((changes.created.len(), changes.deleted.len(), changes.more), (500, 0, 500));
    }

    #[test]
    fn only_the_folders_that_matter_are_watched() {
        let dir = Dir::new();
        for file in ["src/a/b/c.ts", "node_modules/x/y/z.ts", "docs/a/b.md"] {
            dir.write(file, "");
        }
        let folders = |pattern: &str| look(&dir.0, &[pattern.to_string()]).unwrap().1.len();
        assert_eq!((folders("docs/*.md"), folders("src/**/*.ts"), folders("**/*.ts"), folders("no/where/*.ts")), (1, 3, 6, 1));
    }

    #[test]
    fn changes_are_found_wherever_they_happen() {
        let dir = Dir::new();
        dir.write("src/a.ts", "one");
        dir.write("src/gone.ts", "");
        let mut watch = Watch::new(&dir.0, &["src/**/*.ts".to_string()]).unwrap();
        assert!(!watch.is_ready());
        let mut changed = |what: &dyn Fn()| {
            what();
            let start = Instant::now();
            while !watch.is_ready() && start.elapsed() < Duration::from_secs(8) {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(watch.is_ready(), "nothing was noticed");
            watch.changes().unwrap()
        };
        assert_eq!(changed(&|| dir.write("src/a.ts", "longer")), ["src/a.ts"]);
        assert_eq!(changed(&|| dir.write("src/new/deep/b.ts", "")), ["src/new/deep/b.ts"]);
        // Now watched too
        assert_eq!(changed(&|| dir.write("src/new/deep/b.ts", "more")), ["src/new/deep/b.ts"]);
        // As editors do: write aside, then rename
        assert_eq!(
            changed(&|| {
                dir.write("src/tmp~", "from an editor");
                fs::rename(dir.0.join("src/tmp~"), dir.0.join("src/a.ts")).unwrap();
            }),
            ["src/a.ts"]
        );
        assert_eq!(changed(&|| fs::remove_file(dir.0.join("src/gone.ts")).unwrap()), Vec::<String>::new());
        assert_eq!(changed(&|| dir.write("src/notes.md", "")), Vec::<String>::new());
    }
}

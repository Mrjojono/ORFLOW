//! Writes that never leave a half-written file behind.
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Write to a temporary file next to the target, then swap it in.
/// A crash leaves either the old content or the new one, never a mix.
pub fn write_atomic(path: &Path, data: impl AsRef<[u8]>) -> io::Result<()> {
    // Write through symlinks instead of replacing them.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".agentflow-{}.tmp", uuid::Uuid::new_v4()));

    let result = (|| {
        let mut file = File::create_new(&tmp)?;
        file.write_all(data.as_ref())?;
        file.sync_all()?;
        if let Ok(meta) = fs::metadata(&target) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Where the previous version of a file is kept.
pub fn backup_path(path: &Path) -> Option<PathBuf> {
    Some(path.parent()?.join(".backup").join(path.file_name()?))
}

/// Keep a copy of the current content, if there is any. The folder ignores itself in git.
pub fn backup(path: &Path) -> io::Result<()> {
    let (Ok(content), Some(copy)) = (fs::read(path), backup_path(path)) else {
        return Ok(());
    };
    if let Some(dir) = copy.parent() {
        fs::create_dir_all(dir)?;
        let ignore = dir.join(".gitignore");
        if !ignore.exists() {
            fs::write(ignore, "*\n")?;
        }
    }
    write_atomic(&copy, content)
}

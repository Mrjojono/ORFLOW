//! Pages of the web, shown in the browser of the user. The window cannot choose others.

use tauri::Url;

const ALLOWED: [&str; 2] = ["https://github.com/Mrjojono/agent-flow/", "https://docs.anthropic.com/"];

fn checked(link: &str) -> Result<Url, String> {
    Url::parse(link)
        .ok()
        // Once parsed: `..` and the like are resolved
        .filter(|url| ALLOWED.iter().any(|start| url.as_str().starts_with(start)))
        .ok_or_else(|| format!("This address cannot be opened from here: {link}"))
}

#[tauri::command]
pub async fn open_link(link: String) -> Result<(), String> {
    let url = checked(&link)?;
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPDIR").is_some() {
        return open_outside_image(url.as_str());
    }
    tauri_plugin_opener::open_url(url.as_str(), None::<&str>).map_err(|e| e.to_string())
}

/// A browser started from an AppImage must not use the libraries of the image.
#[cfg(target_os = "linux")]
fn open_outside_image(url: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut error = String::new();
    for (program, args) in [("xdg-open", &[][..]), ("gio", &["open"][..])] {
        let mut command = Command::new(program);
        command.args(args).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        agentflow_core::process::leave_image(&mut command);
        match command.spawn() {
            Ok(mut child) => {
                // It can last as long as the browser
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Err(e) => error = format!("{program}: {e}"),
        }
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_pages_can_be_opened() {
        for link in ["https://github.com/Mrjojono/agent-flow/issues/new?title=a", "https://docs.anthropic.com/en/docs/claude-code"] {
            assert!(checked(link).is_ok(), "{link}");
        }
        for link in [
            "https://github.com/Mrjojono/agent-flow/../../someone/else",
            "https://github.com/Mrjojono/agent-flow-other/",
            "https://docs.anthropic.com.example.com/",
            "https://docs.anthropic.com@example.com/",
            "http://docs.anthropic.com/",
            "file:///etc/passwd",
            "--version",
        ] {
            assert!(checked(link).is_err(), "{link}");
        }
    }
}

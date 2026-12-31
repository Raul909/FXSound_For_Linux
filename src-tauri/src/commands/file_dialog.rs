//! Choosing a file to open or to save. The path is picked here, never sent by
//! the page.

use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt as _, FileDialogBuilder};

use crate::settings;

/// The dialog's texts, in the interface language: the page passes them.
pub struct Texts {
    pub title: String,
    /// What the files are called, e.g. "Tonelynx preset".
    pub filter: String,
}

impl Texts {
    /// Use these where the page's own texts can't be shown.
    pub fn or(self, title: &str, filter: &str) -> Self {
        Texts {
            title: printable(self.title, title),
            filter: printable(self.filter, filter),
        }
    }
}

/// `text` if it is short and printable, or else `fallback`.
fn printable(text: String, fallback: &str) -> String {
    if text.is_empty() || text.chars().count() > 100 || text.chars().any(char::is_control) {
        fallback.into()
    } else {
        text
    }
}

fn dialog(app: &AppHandle, texts: Texts) -> FileDialogBuilder<tauri::Wry> {
    app.dialog()
        .file()
        .set_title(texts.title)
        .add_filter(texts.filter, &["json"])
}

/// Ask for a file and read it: its path and its text, or `None` if the dialog
/// was cancelled. A file over `max_bytes`, or one that isn't text, is refused
/// with `refusal`.
pub fn open(
    app: &AppHandle,
    texts: Texts,
    max_bytes: u64,
    refusal: &str,
) -> Result<Option<(PathBuf, String)>, String> {
    let Some(path) = dialog(app, texts).blocking_pick_file() else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > max_bytes {
        return Err(refusal.into());
    }
    let text = std::fs::read_to_string(&path).map_err(|_| refusal.to_string())?;
    Ok(Some((path, text)))
}

/// Ask where to save, then write what `content` returns there. Returns the
/// path, or `None` if the dialog was cancelled.
pub fn save(
    app: &AppHandle,
    texts: Texts,
    file_name: &str,
    content: impl FnOnce() -> String,
) -> Result<Option<PathBuf>, String> {
    let Some(path) = dialog(app, texts)
        .set_file_name(file_name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = settings::export_path(path.into_path().map_err(|e| e.to_string())?);
    settings::write_export(&path, &content()).map_err(|e| e.to_string())?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_short_printable_texts_are_shown() {
        assert_eq!(printable("Exporter".into(), "Export"), "Exporter");
        for bad in [String::new(), "a\nb".into(), "x".repeat(101)] {
            assert_eq!(printable(bad, "Export"), "Export");
        }
    }
}

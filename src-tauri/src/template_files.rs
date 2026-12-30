//! Template export and import commands. The native file dialogs are opened and the files are read
//! and written here, so the webview handles no path and needs no dialog or file permission.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::config_store::ConfigStore;
use crate::session_commands::{self, TemplateImport};
use crate::transport::ConnectionManager;

const EXPORT_FILE_NAME: &str = "simautomate-templates.json";

#[derive(Serialize)]
pub struct TemplateExport {
    count: usize,
    path: String,
}

fn json_dialog(window: &WebviewWindow, title: &str) -> FileDialogBuilder<tauri::Wry> {
    window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .add_filter("JSON", &["json"])
}

/// Waits for the choice made in a dialog opened by `show`; `None` when the user cancels.
async fn chosen_path(
    show: impl FnOnce(Box<dyn FnOnce(Option<FilePath>) + Send>),
) -> Result<Option<PathBuf>, String> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    show(Box::new(move |path| {
        let _ = sender.send(path);
    }));
    receiver
        .await
        .map_err(|_| "The file dialog could not be opened".to_string())?
        .map(FilePath::into_path)
        .transpose()
        .map_err(|err| err.to_string())
}

/// Asks where to save the templates, then writes them. `None` when the user cancels.
#[tauri::command]
pub async fn export_templates(
    window: WebviewWindow,
    store: State<'_, ConfigStore>,
) -> Result<Option<TemplateExport>, String> {
    let dialog = json_dialog(&window, "Export templates").set_file_name(EXPORT_FILE_NAME);
    let Some(path) = chosen_path(|done| dialog.save_file(done)).await? else {
        return Ok(None);
    };
    let count = store.export_templates(&path).await?;
    Ok(Some(TemplateExport {
        count,
        path: path.display().to_string(),
    }))
}

/// Asks for a template file, then imports it. `None` when the user cancels.
#[tauri::command]
pub async fn import_templates(
    window: WebviewWindow,
    store: State<'_, ConfigStore>,
    manager: State<'_, ConnectionManager>,
) -> Result<Option<TemplateImport>, String> {
    let dialog = json_dialog(&window, "Import templates");
    let Some(path) = chosen_path(|done| dialog.pick_file(done)).await? else {
        return Ok(None);
    };
    session_commands::import_templates(&store, &manager, &path)
        .await
        .map(Some)
}

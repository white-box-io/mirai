//! What the host is told about the window when it starts: init data, the workspace and its id, the logs folder.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use serde_json::{Map, Value, json};

use crate::scan::{ScannedExtension, extension_identifier, file_uri};
use crate::utc::logs_folder_name;

/// product.json `urlProtocol`: `mirai://` links.
pub const URL_PROTOCOL: &str = "mirai";

pub struct SessionPaths<'a> {
    /// The folder that holds out-exthost (the host bundle).
    pub app_root: &'a Path,
    /// Mirai's folder for extension state and logs.
    pub user_data: &'a Path,
    /// The project's folders; empty for a window with no project.
    pub folders: &'a [PathBuf],
}

/// <userData>/logs/<session start>/window1, one session start per Mirai process.
pub fn window_logs_path(user_data: &Path) -> PathBuf {
    static SESSION_START: OnceLock<String> = OnceLock::new();
    user_data.join("logs").join(SESSION_START.get_or_init(|| logs_folder_name(SystemTime::now()))).join("window1")
}

/// `IExtensionHostInitData` for a desktop window.
pub fn init_data(paths: &SessionPaths, extensions: &[ScannedExtension], version: &str) -> Value {
    let descriptions: Vec<&Value> = extensions.iter().map(|e| &*e.description).collect();
    let ids: Vec<Value> = extensions.iter().map(|e| extension_identifier(&e.id)).collect();
    // ImplicitActivationEvents.createActivationEventsMap: lowercase ids, extensions without events left out.
    let mut activation_events = Map::new();
    for extension in extensions {
        let events = crate::activation_events::read_activation_events(&extension.id, &extension.description);
        if !events.is_empty() {
            activation_events.insert(extension.id.to_lowercase(), json!(events));
        }
    }
    json!({
        "version": version,
        "quality": null,
        "parentPid": std::process::id(),
        "environment": {
            "isExtensionDevelopmentDebug": false,
            "appName": crate::PRODUCT_NAME,
            "appHost": "desktop",
            "appRoot": file_uri(paths.app_root),
            "appLanguage": "en",
            "isExtensionTelemetryLoggingOnly": false,
            "appUriScheme": URL_PROTOCOL,
            "globalStorageHome": file_uri(&paths.user_data.join("User/globalStorage")),
            "workspaceStorageHome": file_uri(&paths.user_data.join("User/workspaceStorage")),
            "extensionLogLevel": [],
        },
        "workspace": workspace_identity(paths.folders),
        "extensions": {
            "versionId": 1,
            "allExtensions": descriptions,
            "activationEvents": activation_events,
            "myExtensions": ids,
        },
        "telemetryInfo": { "sessionId": "", "machineId": "", "sqmId": "", "devDeviceId": "", "firstSessionDate": "" },
        "logLevel": 3,
        "loggers": [],
        "logsLocation": file_uri(&window_logs_path(paths.user_data).join("exthost")),
        // The local host starts EagerManualStart: the main side sends $startExtensionHost.
        "autoStart": false,
        "remote": { "isRemote": false, "authority": null, "connectionData": null },
        "consoleForward": { "includeStack": false, "logNative": false },
        "uiKind": 1,
    })
}

/// `IStaticWorkspaceData` without folders, or null for a window with no project.
pub fn workspace_identity(folders: &[PathBuf]) -> Value {
    let Some(first) = folders.first() else { return Value::Null };
    let name = first.file_name().map_or_else(|| first.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned());
    json!({ "id": workspace_id(folders), "name": name, "transient": false, "configuration": null, "isUntitled": false })
}

/// `IWorkspaceData`: the identity and each folder's `uri`, `name` and `index`.
pub fn workspace_data(folders: &[PathBuf]) -> Value {
    let mut data = workspace_identity(folders);
    if data.is_null() {
        return data;
    }
    let list: Vec<Value> = folders
        .iter()
        .enumerate()
        .map(|(index, folder)| json!({ "uri": file_uri(folder), "name": folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), "index": index }))
        .collect();
    data["folders"] = json!(list);
    data
}

/// `getSingleFolderWorkspaceIdentifier`: MD5 of the path and the folder's birth time in milliseconds, so a folder
/// created again gets new workspace storage. Several folders: MD5 of their paths, one per line.
pub fn workspace_id(folders: &[PathBuf]) -> String {
    use md5::Digest;
    let digest = match folders {
        [folder] => {
            let birth_time = std::fs::metadata(folder).and_then(|metadata| metadata.created()).ok();
            let millis = birth_time.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|age| age.as_millis().to_string());
            md5::Md5::new().chain_update(folder.to_string_lossy().as_bytes()).chain_update(millis.unwrap_or_default()).finalize()
        }
        folders => {
            let joined: Vec<String> = folders.iter().map(|folder| folder.to_string_lossy().to_lowercase()).collect();
            md5::Md5::new().chain_update(joined.join("\n").as_bytes()).finalize()
        }
    };
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_without_a_project_has_no_workspace() {
        assert_eq!(workspace_identity(&[]), Value::Null);
        assert_eq!(workspace_data(&[]), Value::Null);
    }

    #[test]
    fn workspace_data_lists_every_folder() {
        let folders = [PathBuf::from("first"), PathBuf::from("second")];
        let data = workspace_data(&folders);
        assert_eq!(data["name"], "first");
        assert_eq!(data["folders"][1]["name"], "second");
        assert_eq!(data["folders"][1]["index"], 1);
        assert_eq!(data["id"].as_str().unwrap().len(), 32);
    }

    #[test]
    fn several_folders_have_a_stable_id() {
        let folders = [PathBuf::from("A"), PathBuf::from("b")];
        assert_eq!(workspace_id(&folders), workspace_id(&[PathBuf::from("a"), PathBuf::from("B")]));
    }

    #[test]
    fn init_data_names_mirai() {
        let folders = [std::env::temp_dir()];
        let paths = SessionPaths { app_root: Path::new("app"), user_data: Path::new("data"), folders: &folders };
        let data = init_data(&paths, &[], "1.27.0");
        assert_eq!(data["environment"]["appName"], "Mirai");
        assert_eq!(data["autoStart"], false);
        assert!(data["workspace"]["id"].is_string());
    }
}

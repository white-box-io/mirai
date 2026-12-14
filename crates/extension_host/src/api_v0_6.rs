//! Host side of the extension API in `wit/since_v0.6.0` (used by `zed_extension_api` 0.6 and 0.7).

use crate::download::{DownloadKind, download_file};
use crate::github_release::{Release, latest_release, release_by_tag};
use crate::host_calls::{make_file_executable, plain_get, read_worktree_file, run_command, shell_env, which};
use crate::host_state::{HostState, WorktreeHandle};
use crate::lsp_command::LspCommand;
use anyhow::Result;
use wasmtime::component::{Component, HasSelf, Linker, Resource};
use wasmtime::{Engine, Store};

wasmtime::component::bindgen!({
    path: "wit/since_v0.6.0",
    world: "extension",
    with: { "worktree": crate::host_state::WorktreeHandle },
});

use zed::extension::{common, context_server, dap, github, http_client, lsp, nodejs, platform, process, slash_command};

impl common::Host for HostState {}
impl context_server::Host for HostState {}
impl dap::Host for HostState {
    fn resolve_tcp_template(&mut self, _template: dap::TcpArgumentsTemplate) -> Result<dap::TcpArguments, String> {
        Err("debug adapters are not supported".to_string())
    }
}
impl lsp::Host for HostState {}
impl slash_command::Host for HostState {}

const NO_NODE: &str = "Node.js based extensions are not supported yet";

pub fn language_server_command(engine: &Engine, component: &Component, mut state: HostState, language_server_id: &str) -> Result<LspCommand> {
    let mut linker = Linker::new(engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
    Extension::add_to_linker::<HostState, HasSelf<HostState>>(&mut linker, |state| state)?;
    let worktree = state.push_worktree()?;
    let mut store = Store::new(engine, state);
    let extension = Extension::instantiate(&mut store, component, &linker)?;
    extension.call_init_extension(&mut store)?;
    let command = extension.call_language_server_command(&mut store, language_server_id, worktree)?.map_err(anyhow::Error::msg)?;
    Ok(LspCommand { command: command.command, args: command.args, env: command.env })
}

impl ExtensionImports for HostState {
    fn get_settings(&mut self, _location: Option<SettingsLocation>, _category: String, _key: Option<String>) -> Result<String, String> {
        Ok("{}".to_string())
    }

    fn download_file(&mut self, url: String, file_path: String, file_type: DownloadedFileType) -> Result<(), String> {
        download_file(&self.work_dir, &url, &file_path, download_kind(file_type)).map_err(|error| format!("{error:#}"))
    }

    fn make_file_executable(&mut self, filepath: String) -> Result<(), String> {
        make_file_executable(&self.work_dir, &filepath).map_err(|error| format!("{error:#}"))
    }

    fn set_language_server_installation_status(&mut self, _language_server_name: String, status: LanguageServerInstallationStatus) {
        self.installation_status = Some(match status {
            LanguageServerInstallationStatus::None => String::new(),
            LanguageServerInstallationStatus::Downloading => "downloading".to_string(),
            LanguageServerInstallationStatus::CheckingForUpdate => "checking for update".to_string(),
            LanguageServerInstallationStatus::Failed(reason) => format!("failed: {reason}"),
        });
    }
}

fn download_kind(file_type: DownloadedFileType) -> DownloadKind {
    match file_type {
        DownloadedFileType::Gzip => DownloadKind::Gzip,
        DownloadedFileType::GzipTar => DownloadKind::GzipTar,
        DownloadedFileType::Zip => DownloadKind::Zip,
        DownloadedFileType::Uncompressed => DownloadKind::Uncompressed,
    }
}

impl HostWorktree for HostState {
    fn id(&mut self, _worktree: Resource<WorktreeHandle>) -> u64 {
        1
    }

    fn root_path(&mut self, _worktree: Resource<WorktreeHandle>) -> String {
        self.worktree_root.to_string_lossy().into_owned()
    }

    fn read_text_file(&mut self, _worktree: Resource<WorktreeHandle>, path: String) -> Result<String, String> {
        read_worktree_file(&self.worktree_root, &path).map_err(|error| format!("{error:#}"))
    }

    fn which(&mut self, _worktree: Resource<WorktreeHandle>, binary_name: String) -> Option<String> {
        which(&binary_name)
    }

    fn shell_env(&mut self, _worktree: Resource<WorktreeHandle>) -> Vec<(String, String)> {
        shell_env()
    }

    fn drop(&mut self, _worktree: Resource<WorktreeHandle>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl HostProject for HostState {
    fn worktree_ids(&mut self, _project: Resource<Project>) -> Vec<u64> {
        vec![1]
    }

    fn drop(&mut self, _project: Resource<Project>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl HostKeyValueStore for HostState {
    fn insert(&mut self, _store: Resource<KeyValueStore>, _key: String, _value: String) -> Result<(), String> {
        Err("the key-value store is not supported".to_string())
    }

    fn drop(&mut self, _store: Resource<KeyValueStore>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl github::Host for HostState {
    fn latest_github_release(&mut self, repo: String, options: github::GithubReleaseOptions) -> Result<github::GithubRelease, String> {
        let release = latest_release(&repo, options.require_assets, options.pre_release).map_err(|error| format!("{error:#}"))?;
        Ok(guest_release(release))
    }

    fn github_release_by_tag_name(&mut self, repo: String, tag: String) -> Result<github::GithubRelease, String> {
        release_by_tag(&repo, &tag).map(guest_release).map_err(|error| format!("{error:#}"))
    }
}

fn guest_release(release: Release) -> github::GithubRelease {
    let assets = release.assets.into_iter().map(|asset| github::GithubReleaseAsset { name: asset.name, download_url: asset.download_url }).collect();
    github::GithubRelease { version: release.version, assets }
}

impl platform::Host for HostState {
    fn current_platform(&mut self) -> (platform::Os, platform::Architecture) {
        (current_os(), current_architecture())
    }
}

fn current_os() -> platform::Os {
    if cfg!(windows) {
        platform::Os::Windows
    } else if cfg!(target_os = "macos") {
        platform::Os::Mac
    } else {
        platform::Os::Linux
    }
}

fn current_architecture() -> platform::Architecture {
    if cfg!(target_arch = "aarch64") {
        platform::Architecture::Aarch64
    } else if cfg!(target_arch = "x86") {
        platform::Architecture::X86
    } else {
        platform::Architecture::X8664
    }
}

impl nodejs::Host for HostState {
    fn node_binary_path(&mut self) -> Result<String, String> {
        Err(NO_NODE.to_string())
    }

    fn npm_package_latest_version(&mut self, _package_name: String) -> Result<String, String> {
        Err(NO_NODE.to_string())
    }

    fn npm_package_installed_version(&mut self, _package_name: String) -> Result<Option<String>, String> {
        Err(NO_NODE.to_string())
    }

    fn npm_install_package(&mut self, _package_name: String, _version: String) -> Result<(), String> {
        Err(NO_NODE.to_string())
    }
}

impl process::Host for HostState {
    fn run_command(&mut self, command: process::Command) -> Result<process::Output, String> {
        let output = run_command(&command.command, &command.args, &command.env, &self.worktree_root).map_err(|error| format!("{error:#}"))?;
        Ok(process::Output { status: output.status, stdout: output.stdout, stderr: output.stderr })
    }
}

impl http_client::Host for HostState {
    fn fetch(&mut self, request: http_client::HttpRequest) -> Result<http_client::HttpResponse, String> {
        if !matches!(request.method, http_client::HttpMethod::Get) {
            return Err("only GET requests are supported".to_string());
        }
        let body = plain_get(&request.url).map_err(|error| format!("{error:#}"))?;
        Ok(http_client::HttpResponse { headers: Vec::new(), body })
    }

    fn fetch_stream(&mut self, _request: http_client::HttpRequest) -> Result<Resource<http_client::HttpResponseStream>, String> {
        Err("streamed requests are not supported".to_string())
    }
}

impl http_client::HostHttpResponseStream for HostState {
    fn next_chunk(&mut self, _stream: Resource<http_client::HttpResponseStream>) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    fn drop(&mut self, _stream: Resource<http_client::HttpResponseStream>) -> wasmtime::Result<()> {
        Ok(())
    }
}

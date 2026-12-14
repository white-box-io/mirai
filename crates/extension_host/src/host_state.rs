//! What one extension instance can see: its work folder, the worktree root and its WASI context.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use wasmtime::component::ResourceTable;
use wasmtime_wasi::{DirPerms, FilePerms, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

/// The `worktree` resource handle; the data lives in `HostState`.
pub struct WorktreeHandle;

pub struct HostState {
    wasi: WasiCtx,
    table: ResourceTable,
    pub work_dir: PathBuf,
    pub worktree_root: PathBuf,
    pub installation_status: Option<String>,
}

impl WasiView for HostState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}

impl HostState {
    pub fn new(work_dir: &Path, worktree_root: &Path) -> Result<Self> {
        std::fs::create_dir_all(work_dir).context("could not create the extension work folder")?;
        let mut builder = WasiCtxBuilder::new();
        builder.preopened_dir(work_dir, ".", DirPerms::all(), FilePerms::all())?;
        builder.env("PWD", ".");
        builder.inherit_stderr();
        Ok(Self {
            wasi: builder.build(),
            table: ResourceTable::new(),
            work_dir: work_dir.to_path_buf(),
            worktree_root: worktree_root.to_path_buf(),
            installation_status: None,
        })
    }

    pub fn push_worktree(&mut self) -> Result<wasmtime::component::Resource<WorktreeHandle>> {
        Ok(self.table.push(WorktreeHandle)?)
    }
}

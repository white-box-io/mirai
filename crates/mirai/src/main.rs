#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! mirai.exe: the window (see `mirai.rs`). Terminal commands live in mirai-cli.exe.

fn main() -> anyhow::Result<()> {
    velopack::VelopackApp::build().run();
    mirai::run_window_program()
}

//! Starts the real extension host outside Mirai and reports what happened: how long the handshake took, which
//! extensions activated or failed, and the host's console.
//!
//! exthost-probe --app <folder with out-exthost> --extensions <folder of extensions> [--folder <project>]
//!               [--event <activation event>]... [--seconds <n>] [--bun] [--bench <file> [--runs <n>]]

#[path = "exthost_probe/bench.rs"]
mod bench;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::Map;
use vscode_exthost::node::{self, Search};
use vscode_exthost::scan::{ScannedExtension, scan_extension};
use vscode_exthost::session::{Session, SessionPaths, init_data, workspace_data};
use vscode_exthost::supervisor::Config;
use vscode_exthost::{ExtensionHost, HostOptions, Inbox, Runtime};

fn main() -> anyhow::Result<()> {
    let mut app = None;
    let mut extensions_dir = None;
    let mut folders = Vec::new();
    let mut events = Vec::new();
    let mut seconds = 10u64;
    let mut runtime = Runtime::Node;
    let mut bench_file = None;
    let mut runs = 20usize;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--app" => app = args.next().map(PathBuf::from),
            "--extensions" => extensions_dir = args.next().map(PathBuf::from),
            "--folder" => folders.extend(args.next().map(PathBuf::from)),
            "--event" => events.extend(args.next()),
            "--seconds" => seconds = args.next().and_then(|n| n.parse().ok()).unwrap_or(seconds),
            "--bun" => runtime = Runtime::Bun,
            "--bench" => bench_file = args.next().map(PathBuf::from),
            "--runs" => runs = args.next().and_then(|n| n.parse().ok()).filter(|n| *n > 0).unwrap_or(runs),
            other => anyhow::bail!("unknown argument {other}"),
        }
    }
    let app = app.ok_or_else(|| anyhow::anyhow!("--app <folder with out-exthost> is required"))?;
    if events.is_empty() {
        events = vec!["*".into(), "onStartupFinished".into()];
    }

    let found = node::find(runtime, &Search::default()).map_err(anyhow::Error::msg)?;
    println!("runtime: {} {:?} at {}", runtime.name(), found.version, found.executable.display());

    let mut extensions: Vec<ScannedExtension> = Vec::new();
    if let Some(dir) = &extensions_dir {
        for entry in std::fs::read_dir(dir)?.flatten() {
            let path = entry.path();
            if path.join("package.json").is_file() {
                match scan_extension(&path, false) {
                    Ok(extension) => extensions.push(extension),
                    Err(error) => eprintln!("skipped {}: {error:#}", path.display()),
                }
            }
        }
    }
    extensions.sort_by(|a, b| a.id.cmp(&b.id));
    println!("extensions: {}", extensions.iter().map(|e| e.id.as_str()).collect::<Vec<_>>().join(", "));

    let user_data = std::env::temp_dir().join("mirai-exthost-probe");
    if let Some(file) = bench_file {
        let config = Config {
            runtime,
            executable: found.executable.clone(),
            app_root: app.clone(),
            user_data,
            folders,
            extensions,
            settings: Map::new(),
            version: vscode_exthost::VSCODE_API_VERSION.to_owned(),
            startup_events: events, ui_sink: None,
        };
        if let Err(error) = bench::run(config, &file, runs) {
            eprintln!("bench failed: {error:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let paths = SessionPaths { app_root: &app, user_data: &user_data, folders: &folders };
    let init = init_data(&paths, &extensions, vscode_exthost::VSCODE_API_VERSION);
    let entry = app.join("out-exthost").join("bootstrap-exthost.js");
    vscode_exthost::node_pty_shim::ensure(&app)?;
    let timeout = Duration::from_secs(30);

    let started = Instant::now();
    let options = HostOptions { runtime, executable: &found.executable, entry: &entry, extra_env: Vec::new(), extra_args: Vec::new(), inbox: Inbox::default(), timeout };
    let host = ExtensionHost::start(options, &init)?;
    let handshake = started.elapsed();
    let mut session = Session::new(host);
    let configuration = vscode_exthost::config::init_data(&extensions, &Map::new());
    session.start(&extensions, configuration, workspace_data(&folders), timeout)?;
    println!("handshake: {handshake:?}; started: {:?}", started.elapsed());

    for event in &events {
        if let Err(error) = session.activate_by_event(event, timeout) {
            println!("event {event}: {error:#}");
        }
    }
    session.pump_for(Duration::from_secs(seconds))?;

    println!("pid: {}", session.host.child.id());
    println!("activated: {:?}", session.log.activated);
    println!("activation errors: {:?}", session.log.activation_errors);
    println!("host calls: {}", session.log.host_calls.len());
    for line in session.log.console.iter().rev().take(20).rev() {
        println!("  {line}");
    }

    let stop = Instant::now();
    session.host.shut_down(Duration::from_secs(5));
    println!("shut down in {:?}", stop.elapsed());
    Ok(())
}

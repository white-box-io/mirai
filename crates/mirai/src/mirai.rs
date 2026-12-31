//! Mirai: run AI agents in one native window. Save memory. Work more.
//!
//! Two programs share this library:
//! - `mirai.exe` (windowed): opens the window; `mirai mini-acp` is the Kaggle worker Mirai starts for itself.
//! - `mirai-cli.exe` (console): `serve`, `usage`, `install`, `zed-connect`, `secret-set` print to the terminal.

mod app_log;
mod check;
mod install;

use anyhow::Result;

/// `mirai.exe`: the window, or the Kaggle mini worker when Mirai starts itself in that mode.
pub fn run_window_program() -> Result<()> {
    if let Some(line) = paths::old_folder::move_old_data_folder() {
        eprintln!("{line}");
    }
    match std::env::args().nth(1).as_deref() {
        Some("mini-acp") => tokio::runtime::Runtime::new()?.block_on(agent::mini_agent::run()),
        Some("agent-acp") => run_agent_acp(),
        Some(command) if is_cli_command(command) => run_cli_command(command),
        _ => run_app(),
    }
}

/// Mirai's own agent over ACP on stdin/stdout (`mirai agent-acp`).
fn run_agent_acp() -> Result<()> {
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(mirai_agent::run_stdio())
}

/// `mirai-cli.exe`: terminal commands only.
pub fn run_cli_program() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("mini-acp") => tokio::runtime::Runtime::new()?.block_on(agent::mini_agent::run()),
        Some("agent-acp") => run_agent_acp(),
        Some(command) if is_cli_command(command) => run_cli_command(command),
        _ => {
            print_help();
            Ok(())
        }
    }
}

fn is_cli_command(command: &str) -> bool {
    matches!(command, "serve" | "check" | "secret-set" | "usage" | "install" | "uninstall" | "zed-connect" | "--help" | "-h" | "help")
}

fn run_cli_command(command: &str) -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(2).collect();
    let argument = arguments.first().cloned();
    match command {
        "serve" => run_headless(),
        "check" => {
            let runtime = tokio::runtime::Runtime::new()?;
            runtime.block_on(check::run(arguments))
        }
        "secret-set" => set_secret(argument),
        "usage" => print_usage(argument.and_then(|days| days.parse().ok()).unwrap_or(30)),
        "install" => install::install(),
        "uninstall" => install::uninstall(),
        "zed-connect" => {
            println!("{}", zed_bridge::connect()?);
            Ok(())
        }
        _ => {
            print_help();
            Ok(())
        }
    }
}

fn print_help() {
    println!("mirai.exe                     open the window");
    println!("mirai <folder or file>        open it in Mirai (`mirai .` opens this folder); a running Mirai takes it");
    println!("mirai-cli serve               agents + mirai-mcp on http://127.0.0.1:{}/mcp, no window", paths::mcp_port());
    println!("mirai-cli check [--only=id-prefix] [agent-id…]  start agents, print their state, say hi to the named ones");
    println!("mirai-cli usage [days]        tokens and cost from Claude Code, Codex and OpenCode logs");
    println!("mirai-cli install | uninstall copy to %LOCALAPPDATA%\\Programs\\Mirai + Start menu shortcut");
    println!("mirai-cli zed-connect         add mirai-mcp and the Kaggle agent to Zed's settings");
    println!("mirai-cli secret-set <name>   save a secret (value on stdin) to the encrypted secrets.db");
}

/// `secret-set mirai:<project>:mysql` with the value on stdin (never on the command line).
fn set_secret(name: Option<String>) -> Result<()> {
    let name = name.ok_or_else(|| anyhow::anyhow!("usage: mirai-cli secret-set <name>  (value on stdin)"))?;
    let mut value = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut value)?;
    office::secrets::save(&name, value.trim_end_matches(['\r', '\n']))?;
    println!("saved {name}");
    Ok(())
}

/// `usage [days]`: tokens and cost per provider and the top models.
fn print_usage(days: u32) -> Result<()> {
    let started = std::time::Instant::now();
    let read = usage::refresh()?;
    let report = usage::report(days)?;
    println!("last {days} days (since {}) · {read} log files read in {:.1}s", report.since_day, started.elapsed().as_secs_f32());
    println!("total: {} tokens · ${:.2} (API estimate) · cache saved ${:.2}", report.totals.tokens(), report.totals.cost, report.totals.cache_savings);
    for provider in &report.providers {
        println!("  {:<9} {:>14} tokens  ${:>9.2}", provider.provider, provider.totals.tokens(), provider.totals.cost);
    }
    for model in report.models.iter().take(8) {
        println!("    {:<40} {:>14} tokens  ${:>9.2}", model.model, model.totals.tokens(), model.totals.cost);
    }
    Ok(())
}

fn working_folder() -> String {
    std::env::current_dir().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default()
}

fn import_on_first_run() {
    if agent::import::is_needed() {
        match agent::import::import_all() {
            Ok(report) => eprintln!("mirai: imported {}", report.copied.join(", ")),
            Err(error) => eprintln!("mirai: import failed: {error:#}"),
        }
    }
    agent::brain::ensure_default_rules();
}

fn start_mcp_server(hub: &hub::HubHandle) {
    let hub = hub.clone();
    tokio::spawn(async move {
        if let Err(error) = mirai_mcp::serve(hub).await {
            eprintln!("mirai-mcp off: {error:#}");
        }
    });
}

fn run_headless() -> Result<()> {
    forget_parent_claude_session();
    import_on_first_run();
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let hub = hub::start(working_folder());
        start_mcp_server(&hub);
        println!("mirai serving MCP on http://127.0.0.1:{}/mcp (ctrl+c stops)", paths::mcp_port());
        let _ = tokio::signal::ctrl_c().await;
        hub.save();
    });
    Ok(())
}

/// Drops the variables a parent Claude Code session sets. Terminals and workers copy Mirai's environment, and a
/// Claude started with them thinks it is a child session: it stops saving its transcript, so `--resume` finds nothing.
fn forget_parent_claude_session() {
    let names: Vec<String> = std::env::vars().map(|(name, _)| name).filter(|name| is_parent_session_variable(name)).collect();
    for name in names {
        // SAFETY: called at program start, before other threads read the environment.
        unsafe { std::env::remove_var(name) };
    }
}

fn is_parent_session_variable(name: &str) -> bool {
    name.starts_with("CLAUDE_CODE_") || name == "CLAUDECODE" || name == "CLAUDE_PID"
}

/// `mirai .` / `mirai <folder or file>`: what to open, made absolute against the terminal's folder.
fn command_line_target() -> Option<std::path::PathBuf> {
    let argument = std::env::args().nth(1)?;
    let base = std::env::current_dir().ok()?;
    paths::open_request::resolve(&argument, &base)
}

fn run_app() -> Result<()> {
    let open_target = command_line_target();
    // `mirai://<extension>/…`: Windows starts Mirai with this when a browser hands an extension's sign-in back.
    let app_link = std::env::args().nth(1).and_then(|argument| paths::open_uri::app_link(&argument));
    match std::net::TcpListener::bind(("127.0.0.1", paths::mcp_port())) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            tell_port_reserved();
            return Ok(());
        }
        Err(_) => {
            if let Some(target) = &open_target
                && let Err(error) = send_to_running(target)
            {
                eprintln!("mirai: could not hand {} to the running Mirai: {error}", target.display());
            }
            if let Some(link) = &app_link
                && let Err(error) = post_open(&format!("{{\"uri\":\"{}\"}}", json_escape(link)))
            {
                eprintln!("mirai: could not hand the link to the running Mirai: {error}");
            }
            tell_already_running();
            return Ok(());
        }
    }
    if let Some(target) = open_target {
        paths::open_request::push(target);
    }
    if let Some(link) = app_link {
        paths::open_uri::push(link);
    }
    #[cfg(windows)]
    terminal::use_bundled_conpty();
    forget_parent_claude_session();
    app_log::start();
    workspace::set_app_version(env!("CARGO_PKG_VERSION"));
    import_on_first_run();
    let runtime = tokio::runtime::Runtime::new()?;
    // GPUI owns the main thread; entering the runtime lets window code spawn tokio work.
    let _runtime_guard = runtime.enter();
    let hub = hub::start(working_folder());
    start_mcp_server(&hub);
    let dark = hub.read().dark_theme;
    let app_hub = hub.clone();
    gpui_kit::application().with_assets(ui::app_assets::MiraiAssets).run(move |cx| {
        ui::app_setup::init_look(dark, cx);
        editor_pane::register_vscode_language_settings(cx);
        workspace::open_main_window(app_hub, cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });
    hub.save();
    // Agent pipes keep blocking threads busy, so the runtime would wait for them forever: end the agents,
    // give the rest two seconds, then leave for sure.
    let pool = hub.read().pool.clone();
    pool.kill_all();
    agent::mcp_router::stop_all_servers();
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    std::process::exit(0);
}

/// Hands a `mirai <path>` to the Mirai that already runs, through mirai-mcp's `POST /open`.
fn send_to_running(target: &std::path::Path) -> std::io::Result<()> {
    post_open(&format!("{{\"path\":\"{}\"}}", json_escape(&target.to_string_lossy())))
}

/// `POST /open` with a JSON `body` (`{"path": …}` or `{"uri": …}`) to the running Mirai.
fn post_open(body: &str) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let timeout = Some(std::time::Duration::from_secs(2));
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", paths::mcp_port()))?;
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let request = format!(
        "POST /open HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes())?;
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply);
    if reply.starts_with("HTTP/1.1 200") || reply.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err(std::io::Error::other(reply.lines().next().unwrap_or("no reply").to_string()))
    }
}

fn json_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            control if control < ' ' => escaped.push_str(&format!("\\u{:04x}", control as u32)),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Windows (Hyper-V / WinNAT) sometimes reserves a port range that covers Mirai's port; bind then fails
/// with "access denied", not "in use".
fn tell_port_reserved() {
    let message = format!(
        "Windows has reserved port {} (Hyper-V / WinNAT), so Mirai cannot start.\n\nIn an admin terminal run:\nnet stop winnat\nnet start winnat\n\nThen start Mirai again.",
        paths::mcp_port()
    );
    show_message_box(&message);
}

#[cfg(windows)]
fn show_message_box(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(message).as_ptr(), wide("Mirai").as_ptr(), MB_OK | MB_ICONWARNING) };
}

#[cfg(not(windows))]
fn show_message_box(message: &str) {
    eprintln!("{message}");
}

#[cfg(windows)]
fn tell_already_running() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, MB_ICONINFORMATION, MB_OK, MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow};
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let first_window = unsafe { FindWindowW(std::ptr::null(), wide("Mirai").as_ptr()) };
    if !first_window.is_null() {
        unsafe {
            if IsIconic(first_window) != 0 {
                ShowWindow(first_window, SW_RESTORE);
            }
            SetForegroundWindow(first_window);
        }
        return;
    }
    let text = wide("Mirai is already running. Use the open Mirai window, or close it before starting this one.");
    let title = wide("Mirai");
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

#[cfg(not(windows))]
fn tell_already_running() {
    eprintln!("Mirai is already running.");
}

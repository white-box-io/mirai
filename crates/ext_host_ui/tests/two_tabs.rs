//! Two extension tabs of one installed extension: each host starts by itself, in its own project, and stops when its
//! tab closes. Needs the host bundle, Node and Claude Code installed in Mirai, so it only runs when asked:
//! `cargo test -p ext_host_ui --test two_tabs -- --ignored --nocapture`

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ext_host_ui::config::prepare;
use vscode_exthost::app_host::AppHost;

const EXTENSION: &str = "anthropic.claude-code";
const START_LIMIT: Duration = Duration::from_secs(40);

/// A host for `folder` with its own state folder, and the names of the window requests it makes.
fn start_tab(folder: PathBuf, state: PathBuf) -> (AppHost, Receiver<String>) {
    let mut config = prepare(vec![folder], Some(EXTENSION)).expect("the host can start");
    assert_eq!(config.extensions.len(), 1, "a tab runs only its extension");
    config.user_data = state;
    let (sender, requests) = channel();
    let sender = Mutex::new(sender);
    config.ui_sink = Some(Arc::new(move |request| drop(sender.lock().unwrap().send(request.method))));
    let host = AppHost::default();
    host.start(config);
    (host, requests)
}

fn wait_for_view_provider(requests: &Receiver<String>) {
    let deadline = Instant::now() + START_LIMIT;
    while Instant::now() < deadline {
        if requests.recv_timeout(Duration::from_millis(500)).is_ok_and(|method| method == "$registerWebviewViewProvider") {
            return;
        }
    }
    panic!("the extension did not offer its view in {START_LIMIT:?}");
}

#[test]
#[ignore = "starts real extension hosts"]
fn one_extension_runs_twice_and_closes_alone() {
    let root = std::env::temp_dir().join(format!("mirai-two-tabs-{}", std::process::id()));
    let folder = |name: &str| {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (first, first_requests) = start_tab(folder("project-a"), folder("state"));
    let (second, second_requests) = start_tab(folder("project-b"), folder("state"));
    wait_for_view_provider(&first_requests);
    wait_for_view_provider(&second_requests);
    println!("both tabs offer their view");
    std::thread::sleep(Duration::from_secs(4));

    let second_linked = second.linked().unwrap();
    drop(first);
    assert!(second_linked.is_running(), "closing one tab leaves the other running");
    drop(second);
    assert!(!second_linked.is_running());
    std::fs::remove_dir_all(&root).ok();
}

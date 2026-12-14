//! Starts one agent per provider and prints what its session offers: commands, effort levels, modes, models.
//! `cargo run -p agent --example probe_providers -- <folder> [--hi]`. With `--hi` it sends one short message per
//! provider (a few tokens) and reports whether the agent sends context usage and which commands it lists.

use agent::acp::{AgentEvent, TurnInput};
use agent::pool::Pool;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Seen {
    commands: BTreeSet<String>,
    usage: Option<String>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let say_hi = std::env::args().any(|argument| argument == "--hi");
    // `--agent <id>` probes that one account instead of the first of each provider.
    let arguments: Vec<String> = std::env::args().collect();
    let only_agent = arguments.iter().position(|argument| argument == "--agent").and_then(|position| arguments.get(position + 1)).cloned();
    let specs = agent::settings::load_agents()?;
    let (events, mut event_stream) = tokio::sync::mpsc::unbounded_channel();
    let pool = Pool::new(specs, events);
    pool.run();
    let seen: Arc<Mutex<HashMap<String, Seen>>> = Arc::default();
    let collector = seen.clone();
    tokio::spawn(async move {
        while let Some(pool_event) = event_stream.recv().await {
            let mut seen = collector.lock().unwrap();
            match pool_event.event {
                AgentEvent::SessionUpdate { session_id, update } => {
                    let entry = seen.entry(session_id).or_default();
                    for command in update.get("availableCommands").and_then(|list| list.as_array()).into_iter().flatten() {
                        if let Some(name) = command.get("name").and_then(|name| name.as_str()) {
                            entry.commands.insert(name.trim_start_matches('/').to_string());
                        }
                    }
                }
                AgentEvent::UsageUpdate { session_id, usage } => {
                    seen.entry(session_id).or_default().usage = Some(format!("{:?} / {:?}", usage.used, usage.total));
                }
                _ => {}
            }
        }
    });
    let mut providers_done = BTreeSet::new();
    for (index, slot) in pool.all_agents().iter().enumerate() {
        let provider = slot.spec.provider.clone();
        let limited = slot.status.lock().map(|status| status.limit.is_some()).unwrap_or(false);
        match &only_agent {
            Some(agent_id) if *agent_id != slot.spec.id => continue,
            Some(_) => {}
            None if limited || provider == "kaggle" || !providers_done.insert(provider.clone()) => continue,
            None => {}
        }
        println!("\n=== {provider} ({}) ===", slot.spec.id);
        let opened = tokio::time::timeout(std::time::Duration::from_secs(90), pool.new_session(index, &folder)).await;
        let (connection, info) = match opened {
            Ok(Ok(opened)) => opened,
            Ok(Err(error)) => {
                println!("failed: {error:#}");
                continue;
            }
            Err(_) => {
                println!("timed out");
                continue;
            }
        };
        println!("efforts: {:?}", info.efforts);
        println!("models: {:?} (now {:?})", info.models.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), info.current_model);
        if say_hi {
            let reply = tokio::time::timeout(std::time::Duration::from_secs(120), connection.prompt(&info.session_id, TurnInput::text("hi, reply with one word"))).await;
            match reply {
                Ok(Ok(stop)) => println!("turn ended: {stop}"),
                Ok(Err(error)) => println!("turn failed: {error:#}"),
                Err(_) => println!("turn timed out"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
        let seen = seen.lock().unwrap();
        let session = seen.get(&info.session_id);
        let commands: Vec<String> = session.map(|session| session.commands.iter().cloned().collect()).unwrap_or_default();
        println!("context usage: {}", session.and_then(|session| session.usage.clone()).unwrap_or_else(|| "none".into()));
        println!("compact listed: {}", commands.iter().any(|command| command == "compact"));
        println!("commands ({}): {}", commands.len(), commands.join(", "));
    }
    std::process::exit(0);
}

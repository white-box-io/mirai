use anyhow::Result;
use std::time::{Duration, Instant};

use agent::acp::TurnInput;
use agent::pool::Pool;

pub async fn run(arguments: Vec<String>) -> Result<()> {
    let prefixes: Vec<String> = arguments
        .iter()
        .filter_map(|argument| argument.strip_prefix("--only=").map(str::to_string))
        .collect();
    let ping_ids: Vec<String> = arguments
        .iter()
        .filter(|argument| !argument.starts_with("--"))
        .cloned()
        .collect();
    let mut specs = agent::settings::load_agents()?;
    if !prefixes.is_empty() {
        specs.retain(|spec| prefixes.iter().any(|prefix| spec.id.starts_with(prefix)));
    }
    let (events, _event_stream) = tokio::sync::mpsc::unbounded_channel();
    let pool = Pool::new(specs, events);
    pool.run();
    for index in 0..pool.agent_count() {
        let pool = pool.clone();
        tokio::spawn(async move {
            let _ = pool.activate(index).await;
        });
    }
    wait_until(Duration::from_secs(90), || pool.totals().starting == 0).await;
    print_table(&pool);
    let scratch = paths::home_dir().join(".mirai").join("limit-pings");
    std::fs::create_dir_all(&scratch)?;
    for id in ping_ids {
        let Some(index) = pool.index_of(&id) else {
            println!("{id}: error (agent not found)");
            continue;
        };
        let result = tokio::time::timeout(Duration::from_secs(60), async {
            let (connection, session) = pool.new_session(index, &scratch.to_string_lossy()).await?;
            connection
                .prompt(&session.session_id, TurnInput::text("say hi"))
                .await
        })
        .await;
        match result {
            Ok(Ok(_)) => {
                pool.clear_limit(index);
                println!("{id}: ok");
            }
            Ok(Err(error)) => {
                let message = error.to_string();
                if Pool::is_limited(&pool, index) || agent::pool::is_limit_message(&message) {
                    pool.note_failure(index, &message);
                    println!("{id}: limit: {message}");
                } else {
                    println!("{id}: error: {message}");
                }
            }
            Err(_) => println!("{id}: error: timed out after 60s"),
        }
        pool.release(index);
    }
    pool.kill_all();
    Ok(())
}

async fn wait_until(limit: Duration, done: impl Fn() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

fn print_table(pool: &Pool) {
    println!(
        "{:<22} {:<10} {:<24} RAM MB",
        "id", "state", "limited (reset)"
    );
    for slot in pool.all_agents() {
        let status = slot.status.lock().unwrap();
        let limit = status
            .limit
            .as_ref()
            .map(|limit| format!("yes ({})", limit.reset_at))
            .unwrap_or_else(|| "no".into());
        println!(
            "{:<22} {:<10} {:<24} {}",
            slot.spec.id,
            format!("{:?}", status.state),
            limit,
            status.usage.ram_bytes / 1_048_576
        );
    }
}

//! The brain's card writer: in the background, a cheap model (DeepSeek first, then NVIDIA, OpenRouter and
//! Cloudflare, through the API keys saved in Settings) writes a purpose and a note or two for the files agents touch,
//! so the next agent knows what a file is without opening it. Then each project with a `_Memory` folder
//! gets its notes mirrored to `_Memory/brain/` for Obsidian.
//!
//! It starts with the first agent action the brain hears about, writes at most `PER_HOUR` cards an hour,
//! and waits half an hour after a model fails (no key, quota used up). Nothing runs while the brain is off.

use std::sync::Once;
use std::time::{Duration, Instant};

const PER_HOUR: usize = 60;
const PER_PASS: usize = 8;
const PASS_EVERY: Duration = Duration::from_secs(5 * 60);
const BACK_OFF: Duration = Duration::from_secs(30 * 60);
const PREFERRED: &[&str] = &["deepseek", "nvidia", "openrouter", "or-free", "cloudflare"];

static START: Once = Once::new();

/// Starts the writer once per Mirai run.
pub fn ensure_started() {
    START.call_once(|| {
        let _ = std::thread::Builder::new().name("brain-cards".into()).spawn(run);
    });
}

fn run() {
    let mut written_at: Vec<Instant> = Vec::new();
    let mut paused_until: Option<Instant> = None;
    loop {
        std::thread::sleep(PASS_EVERY);
        if !crate::context_prefs::brain_enabled() || paused_until.is_some_and(|until| Instant::now() < until) {
            continue;
        }
        written_at.retain(|at| at.elapsed() < Duration::from_secs(3600));
        for root in project_brain::open_roots() {
            let room = PER_HOUR.saturating_sub(written_at.len()).min(PER_PASS);
            match write_cards(&root, room) {
                Ok(count) => written_at.extend(std::iter::repeat_n(Instant::now(), count)),
                Err(error) => {
                    eprintln!("[brain] card writer paused for 30 min: {error}");
                    paused_until = Some(Instant::now() + BACK_OFF);
                    break;
                }
            }
            let vault = root.join("_Memory");
            if vault.is_dir() {
                if let Ok(brain) = project_brain::shared(&root) {
                    let result = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).write_vault(&vault.join("brain"));
                    if let Err(error) = result {
                        eprintln!("[brain] could not write the vault of {}: {error}", root.display());
                    }
                }
            }
        }
    }
}

/// Writes up to `room` cards for one project. The brain is not held while the model thinks.
fn write_cards(root: &std::path::Path, room: usize) -> Result<usize, String> {
    if room == 0 {
        return Ok(0);
    }
    let brain = project_brain::shared(root)?;
    let jobs = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).card_jobs(room).map_err(|error| error.to_string())?;
    let mut written = 0;
    for job in jobs {
        let answer = crate::api_keys::ask_preferring(&job.prompt, 220, PREFERRED).map_err(|error| error.to_string())?;
        let Some((purpose, notes)) = project_brain::cards::parse_answer(&answer) else { continue };
        let saved = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).save_written_card(&job.path, &purpose, &notes);
        if matches!(saved, Ok(Ok(_))) {
            written += 1;
        }
    }
    Ok(written)
}

//! Plays one audio file (wav or mp3) on a thread of its own; a new play or `stop_playing` ends the old one.

use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};

static CURRENT: AtomicU64 = AtomicU64::new(0);

pub fn stop_playing() {
    CURRENT.fetch_add(1, Ordering::SeqCst);
}

/// Blocks until the file is played or something else starts or stops playing.
pub(crate) fn play_file(path: &std::path::Path) -> Result<()> {
    let ticket = CURRENT.fetch_add(1, Ordering::SeqCst) + 1;
    let (_stream, handle) = crate::devices::open_output_stream().context("no sound output device")?;
    let sink = rodio::Sink::try_new(&handle)?;
    let file = std::fs::File::open(path)?;
    sink.append(rodio::Decoder::new(std::io::BufReader::new(file)).context("cannot decode the audio")?);
    while !sink.empty() && CURRENT.load(Ordering::SeqCst) == ticket {
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    sink.stop();
    Ok(())
}

//! ElevenLabs over curl.exe. The key goes in a header file, never on the command line.

use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::process::{command, temp_file};

#[derive(Clone, Debug, PartialEq)]
pub struct ElevenVoice {
    pub id: String,
    pub name: String,
}

const API: &str = "https://api.elevenlabs.io/v1";

/// Calls the API and saves the answer in `output`. Fails with the service's own message on a non-200 answer.
fn call(url: &str, api_key: &str, body: Option<&Value>, output: &Path) -> Result<()> {
    let header_file = temp_file("eleven-key", "txt");
    std::fs::write(&header_file, format!("xi-api-key: {}\nContent-Type: application/json\n", api_key.trim()))?;
    let mut curl = command("curl.exe");
    curl.args(["-s", "--max-time", "60", "-w", "%{http_code}", "-o"]).arg(output).arg("-H").arg(format!("@{}", header_file.display()));
    let body_file = temp_file("eleven-body", "json");
    if let Some(body) = body {
        std::fs::write(&body_file, body.to_string())?;
        curl.arg("--data-binary").arg(format!("@{}", body_file.display()));
    }
    let result = curl.arg(url).output();
    let _ = std::fs::remove_file(&header_file);
    let _ = std::fs::remove_file(&body_file);
    let code = String::from_utf8_lossy(&result.context("curl.exe did not run")?.stdout).trim().to_string();
    match code.as_str() {
        "200" => Ok(()),
        "401" | "403" => bail!("ElevenLabs rejected the key ({code})"),
        "000" => bail!("ElevenLabs did not answer in time"),
        _ => bail!("ElevenLabs error {code}: {}", std::fs::read_to_string(output).unwrap_or_default().chars().take(160).collect::<String>()),
    }
}

/// Speech as an mp3 file.
pub(crate) fn synthesize(text: &str, api_key: &str, voice_id: &str, output: &Path) -> Result<()> {
    let url = format!("{API}/text-to-speech/{voice_id}?output_format=mp3_44100_128");
    call(&url, api_key, Some(&json!({ "text": text, "model_id": "eleven_turbo_v2_5" })), output)
}

pub(crate) fn parse_voices(reply: &str) -> Vec<ElevenVoice> {
    let Ok(value) = serde_json::from_str::<Value>(reply) else { return Vec::new() };
    let text = |voice: &Value, key: &str| voice.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    value.get("voices").and_then(Value::as_array).map(|voices| voices.iter().map(|voice| ElevenVoice { id: text(voice, "voice_id"), name: text(voice, "name") }).filter(|voice| !voice.id.is_empty()).collect()).unwrap_or_default()
}

fn fetch_voices(api_key: &str) -> Result<Vec<ElevenVoice>> {
    let output = temp_file("eleven-voices", "json");
    let outcome = call(&format!("{API}/voices"), api_key, None, &output);
    let reply = std::fs::read_to_string(&output).unwrap_or_default();
    let _ = std::fs::remove_file(&output);
    outcome?;
    Ok(parse_voices(&reply))
}

static VOICES: Mutex<(Vec<ElevenVoice>, String)> = Mutex::new((Vec::new(), String::new()));

/// The voices fetched last, and the error from that fetch (empty when fine).
pub fn eleven_voices() -> (Vec<ElevenVoice>, String) {
    VOICES.lock().map(|state| state.clone()).unwrap_or_default()
}

pub fn fetch_eleven_voices_in_background() {
    let api_key = crate::config::load().eleven_key;
    std::thread::spawn(move || {
        let outcome = fetch_voices(&api_key);
        if let Ok(mut state) = VOICES.lock() {
            *state = match outcome {
                Ok(voices) => (voices, String::new()),
                Err(error) => (Vec::new(), format!("{error:#}")),
            };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_voice_list() {
        let voices = parse_voices(r#"{"voices":[{"voice_id":"a1","name":"Rachel"},{"name":"no id"}]}"#);
        assert_eq!(voices, vec![ElevenVoice { id: "a1".into(), name: "Rachel".into() }]);
        assert!(parse_voices("not json").is_empty());
    }
}

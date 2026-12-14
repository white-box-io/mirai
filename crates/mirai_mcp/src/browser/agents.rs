//! Who is calling: each thread gets its own cursor on the page — a lowercase two-word name ("keen fox")
//! and a hue for its soft OKLCH pastel. Both follow the thread id, so an agent keeps them for good.

use browser_bridge::AgentTag;

const ADJECTIVES: [&str; 16] = ["keen", "swift", "calm", "bold", "quiet", "brave", "wry", "sly", "bright", "gentle", "lucky", "nimble", "proud", "sunny", "witty", "mellow"];
const ANIMALS: [&str; 16] = ["fox", "owl", "lynx", "heron", "otter", "crane", "hare", "wren", "panda", "koala", "finch", "moth", "seal", "yak", "ibis", "newt"];

/// 12 hues 30° apart, starting at 15: all equally soft at oklch(0.87 0.09 h).
const HUE_COUNT: u32 = 12;
const HUE_STEP: u32 = 30;
const HUE_START: u32 = 15;

fn hash_of(id: &str) -> u32 {
    id.bytes().fold(5381u32, |hash, byte| hash.wrapping_mul(33) ^ byte as u32)
}

pub fn name_for(id: &str) -> String {
    let hash = hash_of(id);
    format!("{} {}", ADJECTIVES[(hash % 16) as usize], ANIMALS[((hash / 16) % 16) as usize])
}

pub fn hue_for(id: &str) -> u16 {
    let hash = hash_of(id);
    (HUE_START + ((hash / 256) % HUE_COUNT) * HUE_STEP) as u16
}

/// None for you (the leader): the page shows the default "mirai" cursor.
pub fn tag_for(caller_thread: Option<&str>) -> Option<AgentTag> {
    let thread_id = caller_thread?;
    Some(AgentTag { id: thread_id.to_string(), name: name_for(thread_id), hue: hue_for(thread_id) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_keeps_its_name_and_hue() {
        assert_eq!(name_for("t1a2506e55b141"), name_for("t1a2506e55b141"));
        assert_eq!(hue_for("t1a2506e55b141"), hue_for("t1a2506e55b141"));
        let name = name_for("t42");
        assert_eq!(name.split(' ').count(), 2);
        assert_eq!(name, name.to_lowercase());
        assert!(hue_for("anything") < 360);
    }
}

//! Faces for agent team members: 48 Notionists SVGs (CC0, see LICENSE-notionists.txt) built into the app.
//! A member's name picks its face with a stable hash, so the same name always gets the same face.

macro_rules! faces {
    ($($number:literal),* $(,)?) => {
        [$(include_bytes!(concat!("../assets/agent-", $number, ".svg")) as &[u8]),*]
    };
}

static FACES: [&[u8]; 48] = faces!(
    "00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23",
    "24", "25", "26", "27", "28", "29", "30", "31", "32", "33", "34", "35", "36", "37", "38", "39", "40", "41", "42", "43", "44", "45", "46", "47",
);

pub const FACE_COUNT: usize = FACES.len();

/// FNV-1a over the lowercased name: the same on every run and every machine, unlike std's hasher.
pub fn face_index(name: &str) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.trim().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash % FACE_COUNT as u64) as usize
}

/// The SVG markup of the face for `name` (transparent background; the coloured circle goes behind it).
pub fn face_svg(name: &str) -> &'static [u8] {
    FACES[face_index(name)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_name_same_face_and_every_face_is_svg() {
        assert_eq!(face_index("API"), face_index(" api "));
        assert!(FACES.iter().all(|face| face.starts_with(b"<svg")));
        let distinct: std::collections::HashSet<usize> = ["Leader", "API", "UI", "Tester", "Docs", "You"].iter().map(|name| face_index(name)).collect();
        assert!(distinct.len() >= 4);
    }
}

use super::repair_double_encoded;

#[test]
fn repairs_marathi_saved_through_latin1() {
    let original = "रमेश अडसुळ";
    let garbled: String = original.bytes().map(|byte| match byte {
        0x80..=0x9F => ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ'][(byte - 0x80) as usize],
        other => other as char,
    }).collect();
    assert_eq!(repair_double_encoded(garbled), original);
}

#[test]
fn leaves_real_text_alone() {
    assert_eq!(repair_double_encoded("Akash Debnath".into()), "Akash Debnath");
    assert_eq!(repair_double_encoded("रमेश".into()), "रमेश");
    assert_eq!(repair_double_encoded("café".into()), "café");
}

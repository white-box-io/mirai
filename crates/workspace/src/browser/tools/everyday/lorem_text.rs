//! Lorem ipsum filler text of three sizes.

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum LoremSize {
    Sentence,
    Paragraph,
    ThreeParagraphs,
}

const OPENING: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit.";
const WORDS: [&str; 40] = [
    "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore", "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud", "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo", "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate", "velit", "esse", "cillum", "fugiat", "nulla", "pariatur", "excepteur", "sint",
];
const SENTENCES_PER_PARAGRAPH: usize = 5;
const WORDS_PER_SENTENCE: usize = 11;

fn sentence(number: usize) -> String {
    if number == 0 {
        return OPENING.to_string();
    }
    let words: Vec<&str> = (0..WORDS_PER_SENTENCE).map(|step| WORDS[(number * 7 + step * 3) % WORDS.len()]).collect();
    let mut text = words.join(" ");
    text.replace_range(..1, &text[..1].to_uppercase());
    text.push('.');
    text
}

fn paragraph(number: usize) -> String {
    let first = number * SENTENCES_PER_PARAGRAPH;
    (first..first + SENTENCES_PER_PARAGRAPH).map(sentence).collect::<Vec<_>>().join(" ")
}

pub(super) fn lorem_text(size: LoremSize) -> String {
    match size {
        LoremSize::Sentence => sentence(0),
        LoremSize::Paragraph => paragraph(0),
        LoremSize::ThreeParagraphs => (0..3).map(paragraph).collect::<Vec<_>>().join("\n\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn sizes_grow_and_start_with_the_classic_line() {
        let one = lorem_text(LoremSize::Sentence);
        let paragraph = lorem_text(LoremSize::Paragraph);
        let three = lorem_text(LoremSize::ThreeParagraphs);
        assert_eq!(one, OPENING);
        assert!(paragraph.starts_with(OPENING) && paragraph.len() > one.len());
        assert!(three.starts_with(&paragraph));
        assert_eq!(three.matches("\n\n").count(), 2);
    }

    #[::core::prelude::v1::test]
    fn sentences_start_with_a_capital_and_end_with_a_dot() {
        for number in 1..20 {
            let text = sentence(number);
            assert!(text.chars().next().is_some_and(char::is_uppercase));
            assert!(text.ends_with('.'));
        }
    }
}

//! Password generator rules: which characters, how long, and one character of every chosen kind.

use rand::Rng;

pub(super) const MIN_LENGTH: usize = 8;
pub(super) const MAX_LENGTH: usize = 64;
pub(super) const DEFAULT_LENGTH: usize = 20;

const UPPER: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const LOWER: &str = "abcdefghijkmnopqrstuvwxyz";
const DIGITS: &str = "23456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct PasswordOptions {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Default for PasswordOptions {
    fn default() -> Self {
        Self { length: DEFAULT_LENGTH, upper: true, lower: true, digits: true, symbols: true }
    }
}

/// The character sets that are switched on. Lowercase when the person turned everything off.
fn chosen_sets(options: &PasswordOptions) -> Vec<&'static str> {
    let sets: Vec<&'static str> = [(options.upper, UPPER), (options.lower, LOWER), (options.digits, DIGITS), (options.symbols, SYMBOLS)].into_iter().filter(|(on, _)| *on).map(|(_, set)| set).collect();
    if sets.is_empty() { vec![LOWER] } else { sets }
}

fn pick(set: &str, random: &mut impl Rng) -> char {
    let characters: Vec<char> = set.chars().collect();
    characters[random.gen_range(0..characters.len())]
}

/// A password of the wanted length with at least one character of each chosen kind. Pass a CSPRNG.
pub(super) fn generate_password(options: &PasswordOptions, random: &mut impl Rng) -> String {
    let length = options.length.clamp(MIN_LENGTH, MAX_LENGTH);
    let sets = chosen_sets(options);
    let pool: String = sets.concat();
    let mut characters: Vec<char> = sets.iter().map(|set| pick(set, random)).collect();
    while characters.len() < length {
        characters.push(pick(&pool, random));
    }
    for index in (1..characters.len()).rev() {
        characters.swap(index, random.gen_range(0..=index));
    }
    characters.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn made(options: PasswordOptions) -> String {
        generate_password(&options, &mut StdRng::seed_from_u64(7))
    }

    #[::core::prelude::v1::test]
    fn length_is_kept_and_clamped() {
        assert_eq!(made(PasswordOptions::default()).chars().count(), 20);
        assert_eq!(made(PasswordOptions { length: 3, ..Default::default() }).chars().count(), MIN_LENGTH);
        assert_eq!(made(PasswordOptions { length: 500, ..Default::default() }).chars().count(), MAX_LENGTH);
    }

    #[::core::prelude::v1::test]
    fn every_chosen_kind_appears_and_others_never_do() {
        for seed in 0..50 {
            let options = PasswordOptions { length: 8, upper: true, lower: false, digits: true, symbols: false };
            let password = generate_password(&options, &mut StdRng::seed_from_u64(seed));
            assert!(password.chars().any(|character| character.is_ascii_uppercase()));
            assert!(password.chars().any(|character| character.is_ascii_digit()));
            assert!(password.chars().all(|character| character.is_ascii_uppercase() || character.is_ascii_digit()));
        }
    }

    #[::core::prelude::v1::test]
    fn everything_off_falls_back_to_lowercase() {
        let password = made(PasswordOptions { length: 12, upper: false, lower: false, digits: false, symbols: false });
        assert!(password.chars().all(|character| character.is_ascii_lowercase()));
    }

    #[::core::prelude::v1::test]
    fn two_passwords_differ() {
        let mut random = StdRng::seed_from_u64(1);
        let options = PasswordOptions::default();
        assert_ne!(generate_password(&options, &mut random), generate_password(&options, &mut random));
    }
}

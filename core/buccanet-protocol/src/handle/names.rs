//! The names of one time friend names: a friendly adjective and an animal from the two word lists
//! bundled here, shown in camel case after an `@`, such as `@funnyMonkey`. Reading one ignores
//! case, the `@` and the separators a person may type between the words.

use std::fmt;
use std::sync::OnceLock;

use crate::crypto::{self, CryptoError};

const ADJECTIVES: &str = include_str!("adjectives.txt");
const ANIMALS: &str = include_str!("animals.txt");
/// What a person may type between the two words.
const SEPARATORS: [char; 4] = [' ', '-', '_', '.'];

/// The adjectives, sorted and lowercase ASCII.
pub fn adjectives() -> &'static [&'static str] {
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| ADJECTIVES.lines().collect())
}

/// The animals, sorted and lowercase ASCII.
pub fn animals() -> &'static [&'static str] {
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| ANIMALS.lines().collect())
}

fn listed(words: &'static [&'static str], word: &str) -> Option<&'static str> {
    words.binary_search(&word).ok().map(|index| words[index])
}

/// A word drawn at random from `words`. The bias of a 64 bit draw over a list this short is
/// below one in ten trillion.
fn drawn(words: &'static [&'static str]) -> Result<&'static str, CryptoError> {
    let bytes: [u8; 8] = crypto::random(8)?.try_into().map_err(|_| CryptoError::Provider)?;
    Ok(words[(u64::from_be_bytes(bytes) % words.len() as u64) as usize])
}

/// One friend name: an adjective and an animal of the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandleName {
    adjective: &'static str,
    animal: &'static str,
}

impl HandleName {
    /// A name drawn at random.
    pub fn draw() -> Result<Self, CryptoError> {
        Ok(Self { adjective: drawn(adjectives())?, animal: drawn(animals())? })
    }

    /// Reads a name as a person typed it: `@funnyMonkey`, `funny monkey` or `FUNNY-MONKEY`.
    /// None when it does not name an adjective followed by an animal of the lists.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('@').unwrap_or(text);
        let joined: String = text.chars().filter(|c| !SEPARATORS.contains(c)).collect::<String>().to_ascii_lowercase();
        if joined.is_empty() || !joined.bytes().all(|byte| byte.is_ascii_lowercase()) {
            return None;
        }
        (1..joined.len()).find_map(|split| {
            let (adjective, animal) = joined.split_at(split);
            Some(Self { adjective: listed(adjectives(), adjective)?, animal: listed(animals(), animal)? })
        })
    }

    /// The form the keys derive from: `funny-monkey`.
    pub fn normalized(&self) -> String {
        format!("{}-{}", self.adjective, self.animal)
    }
}

/// `@funnyMonkey`.
impl fmt::Display for HandleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut animal = self.animal.chars();
        let first = animal.next().map(|c| c.to_ascii_uppercase()).unwrap_or_default();
        write!(f, "@{}{first}{}", self.adjective, animal.as_str())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn check_list(words: &[&str], least: usize, longest: usize) {
        assert!(words.len() >= least, "{} words", words.len());
        assert!(words.windows(2).all(|pair| pair[0] < pair[1]), "the list is sorted and has no duplicate");
        for word in words {
            assert!((3..=longest).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_lowercase()), "{word}");
        }
    }

    #[test]
    fn the_lists_are_sorted_unique_lowercase_and_apart() {
        check_list(adjectives(), 1_500, 12);
        check_list(animals(), 880, 13);
        let adjectives: HashSet<&str> = adjectives().iter().copied().collect();
        assert!(animals().iter().all(|animal| !adjectives.contains(animal)), "no word is in both lists");
    }

    /// Two names never join into the same letters, so a name typed without separators reads as one name only.
    #[test]
    fn every_name_splits_one_way_only() {
        let animals: HashSet<&str> = animals().iter().copied().collect();
        for short in adjectives() {
            let longer = adjectives().iter().filter(|long| long.len() > short.len() && long.starts_with(short));
            for long in longer {
                let middle = &long[short.len()..];
                let clash = animals.iter().find(|animal| animals.contains(format!("{middle}{animal}").as_str()));
                assert!(clash.is_none(), "{short}{middle}{} reads two ways", clash.unwrap_or(&""));
            }
        }
    }

    #[test]
    fn a_name_reads_back_however_it_is_typed() {
        let name = HandleName::parse("@funnyMonkey").unwrap();
        assert_eq!(name.to_string(), "@funnyMonkey");
        assert_eq!(name.normalized(), "funny-monkey");
        for typed in ["funnymonkey", " @FunnyMonkey ", "funny monkey", "FUNNY-MONKEY", "funny_monkey", "funny.monkey"] {
            assert_eq!(HandleName::parse(typed), Some(name), "{typed}");
        }
        for wrong in ["", "@", "funny", "monkeyfunny", "funnymonkeys", "funny monkey!", "fünnymonkey", "@@funnymonkey"] {
            assert_eq!(HandleName::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn drawn_names_read_back() {
        for _ in 0..200 {
            let name = HandleName::draw().unwrap();
            assert_eq!(HandleName::parse(&name.to_string()), Some(name));
            assert_eq!(HandleName::parse(&name.normalized()), Some(name));
        }
    }
}

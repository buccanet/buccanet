//! The one rule every client follows to show a message of emoji alone larger: one to three
//! emoji, each a whole grapheme (flags, families and skin tones count as one), with nothing else
//! but spaces. Any word makes the emoji their usual size again.

use unicode_segmentation::UnicodeSegmentation;

/// The most emoji a message holds to show larger.
const LARGE_MAX: usize = 3;

/// How many emoji the text holds when it holds nothing else, from 1 to 3; 0 otherwise.
pub fn emoji_only(text: &str) -> u32 {
    let mut count = 0;
    for grapheme in text.graphemes(true).filter(|grapheme| !grapheme.trim().is_empty()) {
        if count == LARGE_MAX || !is_emoji(grapheme) {
            return 0;
        }
        count += 1;
    }
    count as u32
}

fn is_emoji(grapheme: &str) -> bool {
    // A digit or `#` alone is a character: only its keycap sequence is an emoji.
    let plain = grapheme.is_ascii();
    !plain && emojis::get(grapheme).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_alone_show_larger_and_any_word_brings_them_back() {
        assert_eq!(emoji_only("👍"), 1);
        assert_eq!(emoji_only(" 🇫🇷 👨‍👩‍👧 👍🏽 "), 3, "flags, families and skin tones count once");
        assert_eq!(emoji_only("😀😀😀😀"), 0, "four are text sized");
        assert_eq!(emoji_only("ok 👍"), 0);
        assert_eq!(emoji_only("1"), 0);
        assert_eq!(emoji_only("1️⃣"), 1, "a keycap is an emoji");
        assert_eq!(emoji_only(""), 0);
    }
}

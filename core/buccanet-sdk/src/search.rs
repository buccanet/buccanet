//! Finding what this device holds as the person types: rooms by name, contacts, and messages,
//! across rooms or within one, and the message nearest a date. Matching ignores case and accents,
//! so `ecole` finds `École`, and each hit carries where its text matched, in UTF-16 code units as
//! the apps' text views count, so highlights land on the text as shown.

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use crate::changes::time_ms;
use crate::client::Client;
use crate::cold::ColdPage;
use crate::error::SdkError;
use crate::events::{ChatMessage, Contact, RoomInfo};
use crate::gallery::{SharedKind, holds};
use crate::room_state::RoomState;

/// The most message hits one search returns.
const HITS_MAX: usize = 200;

/// Where a text matched, in UTF-16 code units, end excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub message: ChatMessage,
    pub ranges: Vec<TextRange>,
}

/// What a search across the device finds: rooms, contacts, then messages newest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub rooms: Vec<RoomInfo>,
    pub contacts: Vec<Contact>,
    pub messages: Vec<SearchHit>,
}

/// A text folded for matching: lower case without accents, each folded character with the UTF-16
/// span of the character it came from.
struct Folded {
    chars: Vec<char>,
    spans: Vec<(u32, u32)>,
}

fn fold(text: &str) -> Folded {
    let (mut chars, mut spans, mut offset) = (Vec::new(), Vec::new(), 0u32);
    for c in text.chars() {
        let width = c.len_utf16() as u32;
        let bare = c.to_string().nfkd().filter(|d| d.general_category() != GeneralCategory::NonspacingMark).collect::<String>();
        for folded in bare.to_lowercase().chars() {
            chars.push(folded);
            spans.push((offset, offset + width));
        }
        offset += width;
    }
    Folded { chars, spans }
}

/// The query's words, folded; a text matches when it holds every one.
fn terms(query: &str) -> Vec<Vec<char>> {
    query.split_whitespace().map(|word| fold(word).chars).filter(|word| !word.is_empty()).collect()
}

/// Where each term matches `text`, or none when one of them does not.
pub fn matches(text: &str, terms: &[Vec<char>]) -> Option<Vec<TextRange>> {
    if terms.is_empty() {
        return None;
    }
    let folded = fold(text);
    let mut ranges = Vec::new();
    for term in terms {
        let found: Vec<usize> = (0..=folded.chars.len().saturating_sub(term.len()))
            .filter(|&at| folded.chars.len() >= term.len() && folded.chars[at..at + term.len()] == term[..])
            .collect();
        if found.is_empty() {
            return None;
        }
        ranges.extend(found.into_iter().map(|at| TextRange { start: folded.spans[at].0, end: folded.spans[at + term.len() - 1].1 }));
    }
    ranges.sort_by_key(|range| range.start);
    ranges.dedup();
    Some(ranges)
}

/// The messages of a room that match, oldest first.
/// What a search looks for: words, a kind of content, or both.
struct Wanted {
    terms: Vec<Vec<char>>,
    kind: Option<SharedKind>,
}

impl Wanted {
    fn nothing(&self) -> bool {
        self.terms.is_empty() && self.kind.is_none()
    }

    /// Where the words match a message of the kind wanted; no range when only a kind is wanted.
    fn hit(&self, message: &ChatMessage) -> Option<Vec<TextRange>> {
        if message.deleted || message.unreadable || self.kind.is_some_and(|kind| !holds(message, kind)) {
            return None;
        }
        if self.terms.is_empty() { Some(Vec::new()) } else { matches(&message.text, &self.terms) }
    }
}

fn room_hits(room: &RoomState, wanted: &Wanted) -> Vec<SearchHit> {
    let reached = room.reached();
    room.visible()
        .filter_map(|message| wanted.hit(message).map(|ranges| SearchHit { message: room.view(message, reached), ranges }))
        .collect()
}

impl Client {
    /// Rooms, contacts and messages that match `query`, across everything this device holds.
    pub async fn search(&self, query: &str) -> SearchResults {
        let terms = terms(query);
        if terms.is_empty() {
            return SearchResults::default();
        }
        let wanted = Wanted { terms: terms.clone(), kind: None };
        let inner = self.inner.lock().await;
        let named = |name: &Option<String>| name.as_deref().is_some_and(|name| matches(name, &terms).is_some());
        let rooms = inner.state.rooms.values().map(RoomState::info).filter(|room| !room.devices && named(&room.name())).collect();
        let contacts = inner.contact_list().into_iter().filter(|contact| matches(&contact.name, &terms).is_some()).collect();
        drop(inner);
        SearchResults { rooms, contacts, messages: self.message_hits(&wanted).await }
    }

    /// The messages that hold `kind` and match `query` across every room, newest first; an empty
    /// query lists every message of that kind. The filter keeps the query, for search chips.
    pub async fn search_kind(&self, query: &str, kind: SharedKind) -> Vec<SearchHit> {
        self.message_hits(&Wanted { terms: terms(query), kind: Some(kind) }).await
    }

    /// The messages every room holds that match, newest first, the older pages included.
    async fn message_hits(&self, wanted: &Wanted) -> Vec<SearchHit> {
        let (mut messages, older) = {
            let inner = self.inner.lock().await;
            let rooms = inner.state.rooms.values();
            let hot: Vec<SearchHit> = rooms.clone().flat_map(|room| room_hits(room, wanted)).collect();
            let older: Vec<(String, Vec<ColdPage>)> =
                rooms.filter(|room| !room.cold.pages.is_empty()).map(|room| (room.room_id.clone(), room.cold.pages.clone())).collect();
            (hot, older)
        };
        for (room_id, pages) in older {
            messages.extend(self.cold_hits(&room_id, &pages, wanted).await);
        }
        messages.sort_by(|a, b| b.message.at.cmp(&a.message.at));
        messages.truncate(HITS_MAX);
        messages
    }

    /// The messages of one room that match `query`, oldest first, to step through them.
    pub async fn search_room(&self, room_id: &str, query: &str) -> Result<Vec<SearchHit>, SdkError> {
        let wanted = Wanted { terms: terms(query), kind: None };
        let (hot, pages) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            if wanted.nothing() {
                return Ok(Vec::new());
            }
            (room_hits(room, &wanted), room.cold.pages.clone())
        };
        let mut hits = self.cold_hits(room_id, &pages, &wanted).await;
        hits.extend(hot);
        Ok(hits)
    }

    /// The messages of a room's older pages that match, oldest first.
    async fn cold_hits(&self, room_id: &str, pages: &[ColdPage], wanted: &Wanted) -> Vec<SearchHit> {
        let older: Vec<ChatMessage> =
            self.all_cold_messages(pages).await.into_iter().filter(|message| wanted.hit(message).is_some()).collect();
        // Matched again on what shows: some messages leave the list, and their order must not shift.
        let shown = self.shown(room_id, older).await.unwrap_or_default();
        shown.into_iter().filter_map(|message| wanted.hit(&message).map(|ranges| SearchHit { message, ranges })).collect()
    }

    /// The id of the first message written at or after `at_ms`, else the last one before it, to
    /// jump to a date. None in an empty room.
    pub async fn message_near(&self, room_id: &str, at_ms: u64) -> Result<Option<String>, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let visible: Vec<&ChatMessage> = room.visible().collect();
        let after = visible.iter().find(|message| time_ms(&message.at).is_some_and(|at| at >= at_ms));
        Ok(after.or(visible.last()).map(|message| message.id.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, query: &str) -> Option<Vec<(u32, u32)>> {
        matches(text, &terms(query)).map(|ranges| ranges.iter().map(|range| (range.start, range.end)).collect())
    }

    #[test]
    fn matching_ignores_case_and_accents_and_needs_every_word() {
        assert_eq!(found("Rendez-vous à l'École demain", "ecole"), Some(vec![(16, 21)]));
        assert_eq!(found("Café CAFE", "cafe"), Some(vec![(0, 4), (5, 9)]));
        assert_eq!(found("Meet at the café", "meet cafe"), Some(vec![(0, 4), (12, 16)]));
        assert_eq!(found("Meet at the café", "meet tea"), None);
        assert_eq!(found("anything", "   "), None);
    }

    #[test]
    fn ranges_count_utf16_units_as_text_views_do() {
        assert_eq!(found("👍 Ship it", "ship"), Some(vec![(3, 7)]), "the emoji takes two units");
        assert_eq!(found("ﬁne", "fi"), Some(vec![(0, 1)]), "a ligature folds to two letters on one unit");
    }
}

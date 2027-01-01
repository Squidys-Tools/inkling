//! Library view state: card density, kind filter, multi-selection, and search state.

use std::collections::{HashMap, HashSet};

use inkling_protocol::{ImportedFrom, ItemKind, LibraryCard, Space, SpaceKind};

/// Grid card density preset (Small = dense, Medium = balanced default, Large = gallery).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl CardSize {
    /// Target column width in logical points for the masonry solver.
    #[must_use]
    pub const fn target_width(self) -> f32 {
        match self {
            Self::Small => 210.0,
            Self::Medium => 268.0,
            Self::Large => 348.0,
        }
    }

    /// Display label shown in Appearance settings.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Compact",
            Self::Medium => "Balanced",
            Self::Large => "Spacious",
        }
    }

    /// Steps card size up (+1) or down (-1), clamped at both ends.
    #[must_use]
    pub const fn step(self, delta: i8) -> Self {
        match (self, delta) {
            (Self::Small, d) if d > 0 => Self::Medium,
            (Self::Medium, d) if d > 0 => Self::Large,
            (Self::Large, d) if d < 0 => Self::Medium,
            (Self::Medium, d) if d < 0 => Self::Small,
            _ => self,
        }
    }
}

/// Filter applied on top of the active scope (`Everything`, `Space`, `Trash`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KindFilter {
    #[default]
    All,
    Article,
    Note,
    Quote,
    Image,
    Pdf,
    Book,
    Video,
    File,
}

impl KindFilter {
    /// Filter chips shown beneath the search bar.
    pub const ALL: [Self; 9] = [
        Self::All,
        Self::Article,
        Self::Note,
        Self::Quote,
        Self::Image,
        Self::Pdf,
        Self::Book,
        Self::Video,
        Self::File,
    ];

    /// Short editorial chip label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Article => "Articles",
            Self::Note => "Notes",
            Self::Quote => "Quotes",
            Self::Image => "Images",
            Self::Pdf => "PDFs",
            Self::Book => "Books",
            Self::Video => "Videos",
            Self::File => "Files",
        }
    }

    /// Returns whether `kind` matches this filter.
    #[must_use]
    pub const fn matches(self, kind: ItemKind) -> bool {
        match self {
            Self::All => true,
            Self::Article => matches!(kind, ItemKind::Article | ItemKind::Post),
            Self::Note => matches!(kind, ItemKind::Note),
            Self::Quote => matches!(kind, ItemKind::Quote),
            Self::Image => matches!(kind, ItemKind::Image),
            Self::Pdf => matches!(kind, ItemKind::Pdf),
            Self::Book => matches!(kind, ItemKind::Book),
            Self::Video => matches!(kind, ItemKind::Video),
            Self::File => matches!(kind, ItemKind::File),
        }
    }
}

/// What arrives from the library while the window is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryAnswer {
    /// Matches by words and by meaning, best first.
    Query { query: String, ids: Vec<String> },
    /// What a Trail's saved search holds now.
    Trail {
        space_id: String,
        ids: HashSet<String>,
    },
    /// A file that was added, and the Pile it joined.
    Added {
        card: Box<LibraryCard>,
        pile: Option<String>,
        /// The library already had it, so nothing new was saved.
        existing: bool,
        /// It was the only thing added, so an existing one is opened.
        alone: bool,
    },
    /// What an item is closest to in meaning, closest first.
    Similar { id: String, ids: Vec<String> },
    /// A saved article's words with their shape, or none where only plain words are kept.
    Article {
        id: String,
        markdown: Option<String>,
        /// The files of the pictures the Markdown shows.
        pictures: Vec<String>,
    },
    /// Something asked for could not be done; says what in words for the person.
    Failed(String),
}

/// In-memory library snapshot held by [`crate::state::InklingApp`] so `view` never performs I/O.
#[derive(Debug, Clone, Default)]
pub struct LibraryStore {
    pub cards: Vec<LibraryCard>,
    pub bodies: HashMap<String, String>,
    pub notes: HashMap<String, String>,
    pub articles: HashMap<String, String>,
    /// What came with each link brought in from another app.
    pub imports: HashMap<String, ImportedFrom>,
    pub spaces: Vec<Space>,
    pub space_members: HashMap<String, HashSet<String>>,
    /// Items the person took out of each Trail.
    pub trail_exclusions: HashMap<String, HashSet<String>>,
    /// The latest answer to a search: its text, and its matches best first.
    pub found: Option<(String, Vec<String>)>,
    /// What each Trail holds, for the Trails the library has answered.
    pub trails: HashMap<String, HashSet<String>>,
    /// The latest answer to what is like an item: its id, and the others closest first.
    pub similar: Option<(String, Vec<String>)>,
    /// The article being read with its shape: its id and its Markdown.
    pub formatted: Option<(String, String)>,
    pub selected_ids: HashSet<String>,
    pub focused_card_index: Option<usize>,
    pub kind_filter: KindFilter,
    pub card_size: CardSize,
    pub shuffle_index: usize,
    pub error_banner: Option<String>,
    pub active_jobs: usize,
}

/// The tags, folders and note a link arrived with, which search looks through.
fn imported_words(imported: &ImportedFrom) -> impl Iterator<Item = &str> {
    imported
        .tags
        .iter()
        .chain(&imported.folder)
        .chain(&imported.note)
        .map(String::as_str)
}

impl LibraryStore {
    /// Returns active (non-archived) card count.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.cards.iter().filter(|c| !c.archived).count()
    }

    /// Returns archived (Trash) card count.
    #[must_use]
    pub fn trash_count(&self) -> usize {
        self.cards.iter().filter(|c| c.archived).count()
    }

    /// Takes in what arrived; a failure is for the window to show.
    pub fn take_answer(&mut self, answer: LibraryAnswer) {
        match answer {
            LibraryAnswer::Query { query, ids } => self.found = Some((query, ids)),
            LibraryAnswer::Trail { space_id, ids } => {
                self.trails.insert(space_id, ids);
            }
            LibraryAnswer::Similar { id, ids } => self.similar = Some((id, ids)),
            LibraryAnswer::Article { id, markdown, .. } => match markdown {
                Some(markdown) => self.formatted = Some((id, markdown)),
                None => {
                    self.formatted.take_if(|(held, _)| *held == id);
                }
            },
            LibraryAnswer::Added { card, pile, .. } => {
                if let Some(pile) = pile {
                    let members = self.space_members.entry(pile).or_default();
                    members.insert(card.id.clone());
                }
                match self.cards.iter_mut().find(|held| held.id == card.id) {
                    Some(held) => *held = *card,
                    None => self.cards.insert(0, *card),
                }
            }
            LibraryAnswer::Failed(_) => {}
        }
    }

    /// Looks up a card by id.
    #[must_use]
    pub fn card_by_id(&self, id: &str) -> Option<&LibraryCard> {
        self.cards.iter().find(|c| c.id == id)
    }

    /// Looks up a Space by id.
    #[must_use]
    pub fn space_by_id(&self, id: &str) -> Option<&Space> {
        self.spaces.iter().find(|s| s.id == id)
    }

    /// Computes member count for a Space (regular membership or smart query).
    #[must_use]
    pub fn space_count(&self, space: &Space) -> usize {
        self.cards
            .iter()
            .filter(|card| !card.archived && self.card_in_space(card, space))
            .count()
    }

    /// Whether the person took this item out of the Trail.
    #[must_use]
    pub fn excluded_from(&self, trail: &str, id: &str) -> bool {
        self.trail_exclusions
            .get(trail)
            .is_some_and(|ids| ids.contains(id))
    }

    /// Evaluates whether a card belongs to `space`.
    #[must_use]
    pub fn card_in_space(&self, card: &LibraryCard, space: &Space) -> bool {
        match space.kind {
            SpaceKind::Regular => self
                .space_members
                .get(&space.id)
                .is_some_and(|set| set.contains(&card.id)),
            SpaceKind::Smart => {
                if self.excluded_from(&space.id, &card.id) {
                    return false;
                }
                if let Some(ids) = self.trails.get(&space.id) {
                    return ids.contains(&card.id);
                }
                if let Some(ref q_kind) = space.query.kind
                    && ItemKind::parse_or_default(&card.kind) != ItemKind::parse_or_default(q_kind)
                {
                    return false;
                }
                if let Some(ref q_text) = space.query.text {
                    let needle = q_text.trim();
                    if !needle.is_empty() {
                        return self.card_matches_needle(card, needle);
                    }
                }
                true
            }
        }
    }

    /// Zero-allocation case-insensitive field scan checking whether any searchable field on
    /// `card` contains `needle` (ASCII fast path with Unicode fallback).
    #[must_use]
    pub fn card_matches_needle(&self, card: &LibraryCard, needle: &str) -> bool {
        if needle.is_empty() {
            return true;
        }
        if needle.is_ascii() {
            let hit = |opt: Option<&str>| {
                opt.is_some_and(|s| inkling_core::text::contains_ascii_ci(s, needle))
            };
            if hit(card.title.as_deref())
                || hit(card.description.as_deref())
                || hit(card.source_label.as_deref())
                || hit(card.source_url.as_deref())
                || (!card.ocr_text.is_empty()
                    && inkling_core::text::contains_ascii_ci(&card.ocr_text, needle))
                || (!self.bodies.is_empty() && hit(self.bodies.get(&card.id).map(String::as_str)))
                || (!self.notes.is_empty() && hit(self.notes.get(&card.id).map(String::as_str)))
                || (!self.articles.is_empty()
                    && hit(self.articles.get(&card.id).map(String::as_str)))
                || self
                    .imports
                    .get(&card.id)
                    .is_some_and(|imported| imported_words(imported).any(|word| hit(Some(word))))
            {
                return true;
            }
            return false;
        }
        let lower = needle.to_lowercase();
        self.card_haystack(card).contains(&lower)
    }

    /// Lowercase searchable text across a card's title, description, source, OCR, and body.
    #[must_use]
    pub fn card_haystack(&self, card: &LibraryCard) -> String {
        let mut s = String::new();
        if let Some(ref t) = card.title {
            s.push_str(t);
            s.push(' ');
        }
        if let Some(ref d) = card.description {
            s.push_str(d);
            s.push(' ');
        }
        if let Some(ref lbl) = card.source_label {
            s.push_str(lbl);
            s.push(' ');
        }
        if let Some(ref url) = card.source_url {
            s.push_str(url);
            s.push(' ');
        }
        if !card.ocr_text.is_empty() {
            s.push_str(&card.ocr_text);
            s.push(' ');
        }
        if let Some(body) = self.bodies.get(&card.id) {
            s.push_str(body);
            s.push(' ');
        }
        if let Some(note) = self.notes.get(&card.id) {
            s.push_str(note);
            s.push(' ');
        }
        if let Some(article) = self.articles.get(&card.id) {
            s.push_str(article);
        }
        if let Some(imported) = self.imports.get(&card.id) {
            for word in imported_words(imported) {
                s.push(' ');
                s.push_str(word);
            }
        }
        s.to_lowercase()
    }

    /// Filters cards for the current scope (`archived`, optional `space_id`, `query`, and `kind_filter`).
    #[must_use]
    pub fn visible_cards(
        &self,
        archived: bool,
        space_id: Option<&str>,
        query: &str,
    ) -> Vec<&LibraryCard> {
        let space = space_id.and_then(|id| self.space_by_id(id));
        let filter_kind = self.kind_filter != KindFilter::All;
        let trimmed = query.trim();
        let all_ascii = trimmed.is_ascii();
        let mut terms_iter = trimmed.split_whitespace();
        let first_term = terms_iter.next();
        let extra_terms: Vec<&str> = if first_term.is_some() {
            terms_iter.collect()
        } else {
            Vec::new()
        };
        let lower_terms: Vec<String> = if all_ascii || first_term.is_none() {
            Vec::new()
        } else {
            first_term
                .into_iter()
                .chain(extra_terms.iter().copied())
                .map(str::to_lowercase)
                .collect()
        };

        // Until the library answers, the words as typed filter the cards at once.
        let ranks: Option<HashMap<&str, usize>> = self
            .found
            .as_ref()
            .filter(|(asked, _)| first_term.is_some() && asked == trimmed)
            .map(|(_, ids)| ids.iter().map(String::as_str).zip(0..).collect());

        let mut cards: Vec<&LibraryCard> = self
            .cards
            .iter()
            .filter(|card| card.archived == archived)
            .filter(|card| space.is_none_or(|sp| self.card_in_space(card, sp)))
            .filter(|card| {
                !filter_kind
                    || self
                        .kind_filter
                        .matches(ItemKind::parse_or_default(&card.kind))
            })
            .filter(|card| {
                let Some(first) = first_term else {
                    return true;
                };
                // The library's answer also holds cards that match by meaning only, but it is
                // one page long, so a link's imported tags, folder and note are matched here too.
                if let Some(ref ranks) = ranks {
                    if ranks.contains_key(card.id.as_str()) {
                        return true;
                    }
                    if !self.imports.contains_key(&card.id) {
                        return false;
                    }
                }
                if all_ascii {
                    return self.card_matches_needle(card, first)
                        && extra_terms
                            .iter()
                            .all(|term| self.card_matches_needle(card, term));
                }
                let hay = self.card_haystack(card);
                lower_terms.iter().all(|term| hay.contains(term.as_str()))
            })
            .collect();
        if let Some(ref ranks) = ranks {
            cards.sort_by_key(|card| ranks.get(card.id.as_str()).map_or(usize::MAX, |rank| *rank));
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::demo_library_store;

    #[test]
    fn an_answered_search_shows_its_matches_best_first() {
        let mut store = demo_library_store();
        let ids: Vec<String> = store
            .cards
            .iter()
            .filter(|card| !card.archived)
            .map(|card| card.id.clone())
            .take(2)
            .collect();
        let best_first = vec![ids[1].clone(), ids[0].clone()];
        store.take_answer(LibraryAnswer::Query {
            query: "nowhere in any card".to_owned(),
            ids: best_first.clone(),
        });

        let shown = |query: &str| -> Vec<String> {
            store
                .visible_cards(false, None, query)
                .into_iter()
                .map(|card| card.id.clone())
                .collect()
        };
        assert_eq!(shown("nowhere in any card"), best_first);
        // Typing on leaves the old answer behind.
        assert_eq!(shown("nowhere in any cards"), [] as [String; 0]);
    }
}

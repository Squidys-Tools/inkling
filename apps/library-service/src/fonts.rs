//! This computer's own fonts, for PDFs that name a font without carrying it. The fonts that come
//! with the reader write Latin letters alone, so a page in another script would show nothing.

use hayro::hayro_interpret::font::{FontData, FontQuery, StandardFont};
use hayro::hayro_interpret::hayro_cmap::CidFamily;
use hayro::hayro_interpret::FontResolverFn;
use resvg::usvg::fontdb::{Database, FaceInfo, Style, Weight, ID};
use skrifa::{FontRef, MetadataProvider};
use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// Fonts that can write `letters`, for a page whose own fonts and the usual ones cannot.
pub fn that_write(letters: BTreeSet<char>) -> FontResolverFn {
    // One font seldom writes both Chinese and Russian, so each font of the file is matched by the
    // letters it can have.
    let (eastern, others): (BTreeSet<_>, _) = letters.iter().copied().partition(is_eastern);
    let kinds = [others, eastern].map(|kind| {
        if kind.is_empty() {
            letters.clone()
        } else {
            kind
        }
    });
    let able: [OnceLock<Vec<&'static FaceInfo>>; 2] = Default::default();
    let read: Mutex<HashMap<ID, FontData>> = Mutex::default();
    Arc::new(move |query| {
        if matches!(
            usual(query),
            StandardFont::Symbol | StandardFont::ZapfDingBats
        ) {
            return Some(usual(query).get_font_data());
        }
        let kind = usize::from(is_for_eastern(query));
        let able = able[kind].get_or_init(|| faces_that_write(&kinds[kind]));
        let Some(face) = able.iter().min_by_key(|face| distance(face, query)) else {
            return Some(usual(query).get_font_data());
        };
        let mut read = read.lock().ok()?;
        let bytes = match read.entry(face.id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                let bytes = installed().with_face_data(face.id, |bytes, _| bytes.to_vec())?;
                new.insert(Arc::new(bytes))
            }
        };
        Some((bytes.clone(), face.index))
    })
}

fn is_eastern(letter: &char) -> bool {
    matches!(letter, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

fn is_for_eastern(query: &FontQuery) -> bool {
    use CidFamily::{AdobeCNS1, AdobeGB1, AdobeJapan1, AdobeKorea1};
    let FontQuery::Fallback(asked) = query else {
        return false;
    };
    asked
        .character_collection
        .as_ref()
        .is_some_and(|collection| {
            matches!(
                collection.family,
                AdobeCNS1 | AdobeGB1 | AdobeJapan1 | AdobeKorea1
            )
        })
}

fn installed() -> &'static Database {
    static INSTALLED: OnceLock<Database> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        fonts
    })
}

/// Those that write the most of the letters, or none when no font writes any.
fn faces_that_write(letters: &BTreeSet<char>) -> Vec<&'static FaceInfo> {
    let mut most = 1;
    let mut able = Vec::new();
    for face in installed().faces() {
        // macOS has a font that draws a box for every letter there is.
        if plain(&face.post_script_name).starts_with("lastresort") {
            continue;
        }
        let known = installed().with_face_data(face.id, |bytes, index| {
            let known = FontRef::from_index(bytes, index).ok()?.charmap();
            Some(letters.iter().filter(|&&c| known.map(c).is_some()).count())
        });
        let known = known.flatten().unwrap_or_default();
        if known > most {
            able.clear();
            most = known;
        }
        if known == most {
            able.push(face);
        }
    }
    able
}

fn usual(query: &FontQuery) -> StandardFont {
    match query {
        FontQuery::Standard(font) => *font,
        FontQuery::Fallback(asked) => asked.pick_standard_font(),
    }
}

fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// How far a face is from the font that a PDF names: first its name, then its style.
fn distance(face: &FaceInfo, query: &FontQuery) -> impl Ord {
    let usual = plain(usual(query).postscript_name());
    let named = match query {
        FontQuery::Standard(_) => None,
        FontQuery::Fallback(asked) => asked.post_script_name.as_deref().map(plain),
    };
    let alike: &[&str] = if usual.starts_with("times") {
        &[
            "timesnewroman",
            "times",
            "liberationserif",
            "notoserif",
            "dejavuserif",
        ]
    } else if usual.starts_with("courier") {
        &[
            "couriernew",
            "courier",
            "liberationmono",
            "notosansmono",
            "dejavusansmono",
        ]
    } else {
        &[
            "arial",
            "helvetica",
            "liberationsans",
            "notosans",
            "dejavusans",
        ]
    };
    let families: Vec<_> = face.families.iter().map(|(name, _)| plain(name)).collect();
    let is_named = named.is_some_and(|named| {
        let is_it = |family: &String| !family.is_empty() && named.starts_with(family.as_str());
        families.iter().any(is_it)
    });
    let place = alike
        .iter()
        .position(|name| families.iter().any(|family| family == name));
    let is_bold = usual.contains("bold");
    let is_slanted = usual.contains("oblique") || usual.contains("italic");
    (
        Reverse(is_named),
        place.unwrap_or(alike.len()),
        (face.weight >= Weight::SEMIBOLD) != is_bold,
        (face.style != Style::Normal) != is_slanted,
        face.weight.0.abs_diff(if is_bold { 700 } else { 400 }),
        face.monospaced != usual.starts_with("courier"),
        face.post_script_name.clone(),
    )
}

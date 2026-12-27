//! What a user's own AI tools and the `inkling` command may ask, as
//! `packages/library/src/agent-server.ts` answers it. Nothing here edits or deletes, and every
//! call is refused while its switch is off.

use crate::cards::{self, failed, in_order, read_cursor, utf16_prefix, x_post};
use crate::database::Library;
use crate::kinds::{shown, IS_X_POST};
use crate::rpc::Failure;
use crate::search::{find, id_list};
use crate::text::{non_empty, trim};
use crate::writes::{capture_url, create_note, create_quote, text};
use crate::{files, lanes, log, public, spaces};
use base64::prelude::{Engine, BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use rusqlite::{params_from_iter, types::Value as Sql};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// `agentPageLimit` and `agentTextPage` in `packages/contracts/src/agent.ts`.
const PAGE: f64 = 50.0;
const TEXT_PAGE: usize = 20_000;
const EXCERPT: usize = 300;
// Far more than a person's own tools ask, and few enough that a runaway one cannot drain the
// library or keep the computer busy.
const READS_PER_MINUTE: usize = 240;
const SAVES_PER_MINUTE: usize = 30;
/// An image this small stands in for a thumbnail that is not made yet.
const MOST_STAND_IN_BYTES: u64 = 5 * 1024 * 1024;
/// As base64 a file must still fit one message, which is 256 MB at most.
const MOST_FILE_BYTES: u64 = 150 * 1024 * 1024;

const READ_OFF: &str = "Reading is switched off. The user can turn on “Let AI tools read your library” in inkling’s Settings, under AI tools.";
const SAVE_OFF: &str = "Saving is switched off. The user can turn on “Let AI tools save to your library” in inkling’s Settings, under AI tools.";

/// `AgentError`: words for the tool's user, and why.
struct Refusal {
    message: String,
    reason: &'static str,
}

fn refuse(reason: &'static str, message: &str) -> Refusal {
    Refusal {
        message: message.to_string(),
        reason,
    }
}

/// What the library says of a request itself. Anything else can name files, so is not sent.
impl From<String> for Refusal {
    fn from(message: String) -> Self {
        let is_about_the_request = ["invalid storage input: ", "space not found: "]
            .iter()
            .any(|start| message.starts_with(start));
        if is_about_the_request {
            return refuse("failed", &message);
        }
        log::failed("an AI tool's call failed", &message);
        refuse(
            "failed",
            "inkling couldn’t do that. Open inkling to check the library.",
        )
    }
}

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        match failure.code {
            Some(_) => refuse("failed", &failure.message),
            None => failure.message.into_owned().into(),
        }
    }
}

type Answer = Result<Value, Refusal>;

/// The two switches in Settings, kept beside the database so no export carries them.
pub struct Access {
    path: PathBuf,
    read: Cell<bool>,
    save: Cell<bool>,
    reads: RefCell<VecDeque<Instant>>,
    saves: RefCell<VecDeque<Instant>>,
}

impl Access {
    /// Both are off unless the file says otherwise.
    pub fn new(library_directory: &Path) -> Self {
        let path = library_directory.join("agent-access.json");
        let (mut read, mut save) = (false, false);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let kept: Value = serde_json::from_slice(&bytes).unwrap_or_default();
                match (kept["read"].as_bool(), kept["save"].as_bool()) {
                    (Some(may_read), Some(may_save)) => (read, save) = (may_read, may_save),
                    _ => log::warn(
                        "the AI tools settings are not valid, so both start turned off",
                        json!({}),
                    ),
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => log::failed(
                "the AI tools settings could not be read, so both start turned off",
                &error,
            ),
        }
        Access {
            path,
            read: Cell::new(read),
            save: Cell::new(save),
            reads: RefCell::default(),
            saves: RefCell::default(),
        }
    }

    pub fn current(&self) -> Value {
        json!({ "read": self.read.get(), "save": self.save.get() })
    }

    /// Turning a switch off holds even when it cannot be written down.
    pub fn set(&self, next: &Value) -> Result<Value, String> {
        self.read.set(next["read"] == true);
        self.save.set(next["save"] == true);
        let current = self.current();
        files::write_private(&self.path, &current.to_string())
            .map_err(|error| error.to_string())?;
        Ok(current)
    }

    fn admit(&self, saves: bool) -> Result<(), Refusal> {
        let (is_on, taken, most) = if saves {
            (&self.save, &self.saves, SAVES_PER_MINUTE)
        } else {
            (&self.read, &self.reads, READS_PER_MINUTE)
        };
        if !is_on.get() {
            return Err(if saves {
                refuse("save-off", SAVE_OFF)
            } else {
                refuse("read-off", READ_OFF)
            });
        }
        let mut taken = taken.borrow_mut();
        while taken
            .front()
            .is_some_and(|at| at.elapsed() >= Duration::from_secs(60))
        {
            taken.pop_front();
        }
        if taken.len() >= most {
            return Err(refuse(
                "busy",
                "Too many requests in a minute. Wait and try again.",
            ));
        }
        taken.push_back(Instant::now());
        Ok(())
    }
}

fn clip(value: &str) -> String {
    let kept = utf16_prefix(value, EXCERPT);
    if kept.len() == value.len() {
        value.to_string()
    } else {
        format!("{kept}…")
    }
}

/// A card's or a whole item's.
fn summary(item: &Value) -> Value {
    let said = |name: &str| item[name].as_str().filter(|text| !text.is_empty());
    let excerpt = said("description").or(said("ocrText")).unwrap_or_default();
    let kind = item["kind"].as_str().unwrap_or_default();
    let is_post = x_post(&item["metadata"]).is_some();
    json!({
        "id": item["id"],
        "kind": shown(kind, item["sourceUrl"].as_str(), is_post),
        "title": clip(trim(item["title"].as_str().unwrap_or_default())),
        "url": item["sourceUrl"],
        "excerpt": clip(trim(excerpt)),
        "savedAt": item["createdAt"],
    })
}

/// An item's own words as plain text, a note's as its markdown. Never the article's HTML.
fn words_of(item: &Value) -> String {
    let metadata = &item["metadata"];
    let or_title = |name: &str| {
        let found = non_empty(metadata[name].as_str()).or(non_empty(item["title"].as_str()));
        found.unwrap_or_default().to_string()
    };
    if item["kind"] == "quote" {
        return or_title("quoteText");
    }
    let body = non_empty(item["body"].as_str());
    let said = |name: &str| non_empty(metadata[name].as_str()).filter(|_| body.is_none());
    let parts = [
        body,
        said("text"),
        said("extractedText"),
        non_empty(item["ocrText"].as_str()),
    ];
    let mut words: Vec<&str> = Vec::new();
    for part in parts.into_iter().flatten() {
        if !words.contains(&part) {
            words.push(part);
        }
    }
    if words.is_empty() {
        return item["description"].as_str().unwrap_or_default().to_string();
    }
    words.join("\n\n")
}

/// At most one page of `text`, without cutting a character in half. Offsets count as JavaScript
/// does, in UTF-16 units.
fn text_page(text: &str, offset: &Value) -> Value {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = (offset.as_f64().unwrap_or_default().max(0.0) as usize).min(units.len());
    let mut end = (start + TEXT_PAGE).min(units.len());
    if end < units.len() && (0xd800..0xdc00).contains(&units[end - 1]) {
        end -= 1;
    }
    json!({
        "text": String::from_utf16_lossy(&units[start..end]),
        "textOffset": start,
        "textLength": units.len(),
        "nextTextOffset": (end < units.len()).then_some(end),
    })
}

fn page_size(limit: &Value) -> i64 {
    match limit.as_f64().unwrap_or(20.0).trunc() {
        0.0 => 20,
        limit => limit.clamp(1.0, PAGE) as i64,
    }
}

/// The id and save time of the unarchived items that the filters leave, newest saved first. The
/// kind a card shows is not a column, so it is sorted out here, from light rows.
fn narrowed(
    library: &Library,
    filters: &Value,
    ids: Option<&[String]>,
    after: Vec<Sql>,
    limit: Option<i64>,
) -> Result<Vec<(String, i64)>, String> {
    let kind = text(filters, "kind");
    let time = |name: &str| filters[name].as_f64().map_or(Sql::Null, Sql::Real);
    let mut values = vec![
        id_list(ids),
        time("since"),
        time("until"),
        // Without a limit when the kind has still to be sorted out.
        Sql::Integer(limit.filter(|_| kind.is_none()).unwrap_or(-1)),
    ];
    let keyset = if after.is_empty() {
        ""
    } else {
        "AND (created_at, id) < (?5, ?6)"
    };
    values.extend(after);
    let sql = format!(
        "SELECT id, created_at, kind,
         CASE WHEN lower(kind) IN ('article', 'url') THEN source_url END, {IS_X_POST}
         FROM items WHERE archived = 0
         AND (?1 IS NULL OR id IN (SELECT value FROM json_each(?1)))
         AND (?2 IS NULL OR created_at >= ?2) AND (?3 IS NULL OR created_at <= ?3) {keyset}
         ORDER BY created_at DESC, id DESC LIMIT ?4"
    );
    let mut statement = library.connection.prepare_cached(&sql).map_err(failed)?;
    let mut rows = statement.query(params_from_iter(values)).map_err(failed)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().map_err(failed)? {
        let mut read = || {
            if let Some(kind) = kind {
                let stored: String = row.get(2)?;
                let source_url: Option<String> = row.get(3)?;
                if shown(&stored, source_url.as_deref(), row.get(4)?) != kind {
                    return Ok(());
                }
            }
            found.push((row.get(0)?, row.get(1)?));
            Ok(())
        };
        read().map_err(failed)?;
    }
    Ok(found)
}

async fn of_space(library: &Rc<Library>, input: &Value) -> Result<Option<Vec<String>>, String> {
    match text(input, "spaceId") {
        Some(id) => spaces::item_ids(library, id).await.map(Some),
        None => Ok(None),
    }
}

async fn search(library: &Rc<Library>, input: &Value) -> Answer {
    let query = text(input, "query").unwrap_or_default();
    if trim(query).is_empty() {
        return Ok(json!({ "items": [] }));
    }
    let mut only = of_space(library, input).await?;
    if ["kind", "since", "until"]
        .iter()
        .any(|filter| !input[*filter].is_null())
    {
        let left = narrowed(library, input, only.as_deref(), Vec::new(), None)?;
        only = Some(left.into_iter().map(|(id, _)| id).collect());
    }
    let cap = page_size(&input["limit"]);
    let cards = find(library, query, cap, true, only.as_deref()).await?;
    Ok(json!({ "items": cards.iter().map(summary).collect::<Vec<_>>() }))
}

async fn list(library: &Rc<Library>, input: &Value) -> Answer {
    let ids = of_space(library, input).await?;
    let limit = page_size(&input["limit"]);
    // In base64, so that `inkling list` can print one that needs no quoting in any shell.
    let cursor = text(input, "cursor").map(|cursor| {
        let plain = BASE64_URL_SAFE_NO_PAD.decode(cursor).unwrap_or_default();
        String::from_utf8(plain).unwrap_or_default()
    });
    let after = read_cursor(&json!({ "cursor": cursor }), 2)?;
    // One more than the page tells whether another follows.
    let mut found = narrowed(library, input, ids.as_deref(), after, Some(limit + 1))?;
    let more = found.len() as i64 > limit;
    found.truncate(limit as usize);
    let next = found.last().filter(|_| more).map(|(id, saved)| {
        let cursor = json!([saved, id]).to_string();
        BASE64_URL_SAFE_NO_PAD.encode(cursor)
    });
    // Only the page's cards are read whole.
    let ids: Vec<String> = found.into_iter().map(|(id, _)| id).collect();
    let cards = in_order(library, &ids)?;
    Ok(json!({ "items": cards.iter().map(summary).collect::<Vec<_>>(), "next": next }))
}

/// The Trash is not part of the library an AI tool sees.
fn shown_item(library: &Library, input: &Value) -> Answer {
    cards::detail(library, text(input, "id").unwrap_or_default())?
        .filter(|item| item["archived"] == false)
        .ok_or_else(|| refuse("not-found", "No item has that id."))
}

/// The last part of an asset's path, which is written with either slash.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn item(library: &Library, input: &Value) -> Answer {
    let item = shown_item(library, input)?;
    let member = spaces::of_item(library, &json!({ "itemId": item["id"] }))?;
    let member = member.as_array().map_or(&[][..], Vec::as_slice);
    let all = cards::spaces(library)?;
    let names = all.as_array().into_iter().flatten();
    let names: Vec<&Value> = names
        .filter(|space| member.contains(&space["id"]))
        .map(|space| &space["name"])
        .collect();
    let mut answer = summary(&item);
    let page = text_page(&words_of(&item), &input["textOffset"]);
    if let (Some(answer), Value::Object(page)) = (answer.as_object_mut(), page) {
        answer.extend(page);
    }
    answer["note"] = item["note"].clone();
    answer["attribution"] = json!(item["metadata"]["attribution"].as_str());
    answer["spaces"] = json!(names);
    let file = item["localAssetPath"]
        .as_str()
        .filter(|path| !path.is_empty());
    answer["file"] = json!(file.map(|path| json!({ "name": file_name(path) })));
    let has_thumbnail = item["thumbnailPath"]
        .as_str()
        .is_some_and(|path| !path.is_empty());
    answer["hasImage"] = json!(has_thumbnail || item["kind"] == "image");
    Ok(answer)
}

fn image_type(path: &str) -> Option<&'static str> {
    let (_, extension) = file_name(path).rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "gif" => "image/gif",
        "jpeg" | "jpg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        _ => return None,
    })
}

/// A file crosses the connection as bytes, so no caller needs a path into the library.
async fn asset(library: &Library, path: &str, most: u64, mime_type: Option<&str>) -> Answer {
    let found = lanes::file(library, &json!(path))?;
    let found = PathBuf::from(found["path"].as_str().unwrap_or_default());
    let read = tokio::task::spawn_blocking(move || {
        if std::fs::metadata(&found)?.len() > most {
            return Ok(None);
        }
        std::fs::read(&found).map(|bytes| Some(BASE64_STANDARD.encode(bytes)))
    });
    let read: std::io::Result<Option<String>> = read.await.map_err(|error| error.to_string())?;
    let bytes = read
        .map_err(|error| error.to_string())?
        .ok_or_else(|| refuse("not-found", "That file is too large to send."))?;
    let mime_type = mime_type
        .filter(|kind| !kind.is_empty())
        .or(image_type(path))
        .unwrap_or("application/octet-stream");
    Ok(json!({ "fileName": file_name(path), "mimeType": mime_type, "bytes": bytes }))
}

async fn image(library: &Library, input: &Value) -> Answer {
    let item = shown_item(library, input)?;
    let there = |path: &Value| {
        let path = path.as_str().filter(|path| !path.is_empty());
        path.map(String::from)
    };
    let original = there(&item["localAssetPath"])
        .filter(|path| item["kind"] == "image" && image_type(path).is_some());
    let picture = there(&item["thumbnailPath"])
        .or_else(|| there(&item["metadata"]["leadImagePath"]))
        .or(original)
        .ok_or_else(|| refuse("not-found", "That item has no picture yet."))?;
    asset(library, &picture, MOST_STAND_IN_BYTES, None).await
}

async fn file(library: &Library, input: &Value) -> Answer {
    let item = shown_item(library, input)?;
    let path = item["localAssetPath"]
        .as_str()
        .filter(|path| !path.is_empty());
    let path = path.ok_or_else(|| refuse("not-found", "That item keeps no file."))?;
    let mime_type = item["metadata"]["mimeType"].as_str();
    asset(library, path, MOST_FILE_BYTES, mime_type).await
}

fn all_spaces(library: &Library) -> Answer {
    let all = cards::spaces(library)?;
    let all = all.as_array().into_iter().flatten();
    Ok(all
        .map(|space| {
            let is_regular = space["kind"] == "regular";
            json!({
                "id": space["id"],
                "name": space["name"],
                "smart": !is_regular,
                // Only running a Smart Space would count it.
                "itemCount": is_regular.then(|| space["itemCount"].as_i64().unwrap_or_default()),
            })
        })
        .collect())
}

fn save_link(library: &Library, input: &Value) -> Answer {
    // The same rule as a link from a web page: an AI tool may have read it from one, so it must
    // not make inkling fetch a device on the user's network.
    let url = public::web_url(text(input, "url").unwrap_or_default()).ok_or_else(|| {
        refuse(
            "failed",
            "Give a full http or https address of a public website.",
        )
    })?;
    Ok(capture_url(
        library,
        &json!({ "sourceUrl": url.as_str(), "title": input["title"], "captureSource": "agent" }),
    )?)
}

async fn save(library: &Rc<Library>, tag: &str, input: &mut Value) -> Answer {
    let item = match tag {
        "agentSaveLink" => save_link(library, input)?,
        "agentSaveNote" => create_note(
            library,
            &json!({ "body": input["text"], "title": input["title"] }),
        )?,
        "agentSaveQuote" => create_quote(
            library,
            &json!({
                "body": input["text"],
                "attribution": input["attribution"],
                "sourceUrl": input["url"],
            }),
        )?,
        _ => {
            let mut file = json!({ "fileName": input["fileName"], "bytes": input["bytes"].take() });
            files::save(library, &mut file).await?
        }
    };
    let status = if item["restored"] == true {
        "restored"
    } else if item["existing"] == true {
        "existing"
    } else {
        "created"
    };
    Ok(json!({ "id": item["id"], "status": status }))
}

/// One call's `exit`, as `rpc.rs` sends it. A name outside `AgentRpcs` answers as any unknown one.
pub async fn answer(library: &Rc<Library>, tag: &str, input: &mut Value) -> Value {
    let calls = async {
        let saves = tag.starts_with("agentSave");
        library.agents.admit(saves)?;
        match tag {
            "agentSearch" => search(library, input).await,
            "agentList" => list(library, input).await,
            "agentItem" => item(library, input),
            "agentImage" => image(library, input).await,
            "agentFile" => file(library, input).await,
            "agentSpaces" => all_spaces(library),
            _ => save(library, tag, input).await,
        }
    };
    match calls.await {
        Ok(value) => json!({ "_tag": "Success", "value": value }),
        Err(Refusal { message, reason }) => {
            let error = json!({ "_tag": "AgentError", "message": message, "reason": reason });
            json!({ "_tag": "Failure", "cause": [{ "_tag": "Fail", "error": error }] })
        }
    }
}

/// `AgentRpcs` in `packages/contracts/src/agent.ts`.
pub const CALLS: [&str; 10] = [
    "agentSearch",
    "agentList",
    "agentItem",
    "agentImage",
    "agentFile",
    "agentSpaces",
    "agentSaveLink",
    "agentSaveNote",
    "agentSaveQuote",
    "agentSaveFile",
];

use rmcp::schemars;
use serde::Deserialize;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchParams {
    #[schemars(description = "Search query string (plain text, no operators)")]
    pub query: String,
    #[schemars(description = "Maximum number of items to return (capped at 50)")]
    pub limit: Option<u32>,
    #[schemars(
        description = "Optional item kind filter (article, note, quote, image, video, book, pdf, post, link)"
    )]
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListParams {
    #[schemars(description = "Opaque pagination cursor from a previous list call")]
    pub cursor: Option<String>,
    #[schemars(description = "Maximum number of items to return (capped at 50)")]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetItemParams {
    #[schemars(description = "ID of the library item")]
    pub id: String,
    #[schemars(description = "Character offset into the item's text for paginated reads")]
    pub text_offset: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct IdOnlyParams {
    #[schemars(description = "ID of the library item")]
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveLinkParams {
    #[schemars(description = "Public HTTP(S) URL to save")]
    pub url: String,
    #[schemars(description = "Optional title override")]
    pub title: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveNoteParams {
    #[schemars(description = "Markdown note body")]
    pub text: String,
    #[schemars(description = "Optional note title")]
    pub title: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveQuoteParams {
    #[schemars(description = "Quoted text")]
    pub text: String,
    #[schemars(description = "Optional author or source attribution")]
    pub attribution: Option<String>,
    #[schemars(description = "Optional source URL")]
    pub url: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveFileParams {
    #[schemars(description = "Original file name")]
    pub file_name: String,
    #[schemars(description = "Base64-encoded file contents")]
    pub base64_bytes: String,
}

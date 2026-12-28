//! Crisp vector SVG icon catalog for Inkling (16px viewBox, stroke-based editorial icons).

use rune::Icon;

/// Grid / Everything library icon.
pub static EVERYTHING: Icon = Icon {
    name: "inkling-everything",
    view: 16.0,
    body: r#"<rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="9" y="2.5" width="4.5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="2.5" y="9" width="4.5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="9" y="9" width="4.5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/>"#,
};

/// Shuffle deck icon.
pub static SHUFFLE: Icon = Icon {
    name: "inkling-shuffle",
    view: 16.0,
    body: r#"<path d="M2.5 4.5H5.2L10.8 11.5H13.5M11.5 9.5L13.5 11.5L11.5 13.5M2.5 11.5H5.2L6.9 9.3M9.1 6.7L10.8 4.5H13.5M11.5 2.5L13.5 4.5L11.5 6.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Trash / archive icon.
pub static TRASH: Icon = Icon {
    name: "inkling-trash",
    view: 16.0,
    body: r#"<path d="M3 4.5H13M6 4.5V3.2C6 2.8 6.3 2.5 6.7 2.5H9.3C9.7 2.5 10 2.8 10 3.2V4.5M4.3 4.5L5 12.6C5 13.1 5.4 13.5 5.9 13.5H10.1C10.6 13.5 11 13.1 11 12.6L11.7 4.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Settings gear icon.
pub static SETTINGS: Icon = Icon {
    name: "inkling-settings",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 2.2V3.6M8 12.4V13.8M2.2 8H3.6M12.4 8H13.8M3.9 3.9L4.9 4.9M11.1 11.1L12.1 12.1M12.1 3.9L11.1 4.9M4.9 11.1L3.9 12.1" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#,
};

/// Search magnifier icon.
pub static SEARCH: Icon = Icon {
    name: "inkling-search",
    view: 16.0,
    body: r#"<circle cx="7.2" cy="7.2" r="4.2" stroke="currentColor" stroke-width="1.35" fill="none"/><path d="M10.4 10.4L13.5 13.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>"#,
};

/// Plus / Add icon.
pub static PLUS: Icon = Icon {
    name: "inkling-plus",
    view: 16.0,
    body: r#"<path d="M8 3.2V12.8M3.2 8H12.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

/// Close / dismiss X icon.
pub static CLOSE: Icon = Icon {
    name: "inkling-close",
    view: 16.0,
    body: r#"<path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

/// Back chevron left.
pub static CHEVRON_LEFT: Icon = Icon {
    name: "inkling-chevron-left",
    view: 16.0,
    body: r#"<path d="M9.8 3.5L5.3 8L9.8 12.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Forward chevron right.
pub static CHEVRON_RIGHT: Icon = Icon {
    name: "inkling-chevron-right",
    view: 16.0,
    body: r#"<path d="M6.2 3.5L10.7 8L6.2 12.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Note / writing document icon.
pub static NOTE: Icon = Icon {
    name: "inkling-note",
    view: 16.0,
    body: r#"<path d="M4 2.5H9.5L12.5 5.5V13.5H4V2.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M6 7.5H10.5M6 10H9" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#,
};

/// Quote icon.
pub static QUOTE: Icon = Icon {
    name: "inkling-quote",
    view: 16.0,
    body: r#"<path d="M4 9.5H6.5V12H4V9.5ZM4 9.5C4 6.8 5.1 5 7 4.2M9.5 9.5H12V12H9.5V9.5ZM9.5 9.5C9.5 6.8 10.6 5 12.5 4.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Link / web page icon.
pub static LINK: Icon = Icon {
    name: "inkling-link",
    view: 16.0,
    body: r#"<path d="M6.6 9.4L9.4 6.6M5.2 10.8L4 12C2.9 13.1 2.9 10.9 4 9.8L5.8 8M10.8 5.2L12 4C13.1 2.9 13.1 5.1 12 6.2L10.2 8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/><path d="M6.5 5.5L8.2 3.8C9.3 2.7 11.1 2.7 12.2 3.8C13.3 4.9 13.3 6.7 12.2 7.8L10.5 9.5M9.5 10.5L7.8 12.2C6.7 13.3 4.9 13.3 3.8 12.2C2.7 11.1 2.7 9.3 3.8 8.2L5.5 6.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#,
};

/// Image / photo icon.
pub static IMAGE: Icon = Icon {
    name: "inkling-image",
    view: 16.0,
    body: r#"<rect x="2.5" y="3" width="11" height="10" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="6" cy="6.2" r="1.1" fill="currentColor"/><path d="M3 11.2L6.2 8.2L8.8 10.5L10.7 8.8L13 11.2" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Book / EPUB icon.
pub static BOOK: Icon = Icon {
    name: "inkling-book",
    view: 16.0,
    body: r#"<path d="M3.5 3.2C3.5 2.8 3.8 2.5 4.2 2.5H11.8C12.2 2.5 12.5 2.8 12.5 3.2V12.8C12.5 13.2 12.2 13.5 11.8 13.5H4.2C3.8 13.5 3.5 13.2 3.5 12.8V3.2Z" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M5.8 2.5V13.5" stroke="currentColor" stroke-width="1.2"/>"#,
};

/// Video / play icon.
pub static VIDEO: Icon = Icon {
    name: "inkling-video",
    view: 16.0,
    body: r#"<rect x="2.5" y="3.5" width="11" height="9" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M6.8 6L10.4 8L6.8 10V6Z" fill="currentColor"/>"#,
};

/// Generic file / PDF icon.
pub static FILE: Icon = Icon {
    name: "inkling-file",
    view: 16.0,
    body: r#"<path d="M4 2.5H9L12.5 6V13.5H4V2.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M9 2.5V6H12.5" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#,
};

/// Space / folder icon.
pub static SPACE: Icon = Icon {
    name: "inkling-space",
    view: 16.0,
    body: r#"<path d="M2.5 4.5C2.5 3.9 3 3.5 3.5 3.5H6.4L7.7 4.9H12.5C13.1 4.9 13.5 5.4 13.5 5.9V11.5C13.5 12.1 13.1 12.5 12.5 12.5H3.5C3 12.5 2.5 12.1 2.5 11.5V4.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#,
};

/// Smart Space sparkles icon.
pub static SPARKLES: Icon = Icon {
    name: "inkling-sparkles",
    view: 16.0,
    body: r#"<path d="M8 2.2L9.2 6.2L13.2 7.4L9.2 8.6L8 12.6L6.8 8.6L2.8 7.4L6.8 6.2L8 2.2Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#,
};

/// Sidebar toggle icon.
pub static SIDEBAR: Icon = Icon {
    name: "inkling-sidebar",
    view: 16.0,
    body: r#"<rect x="2.5" y="3" width="11" height="10" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M6.2 3V13" stroke="currentColor" stroke-width="1.3"/>"#,
};

/// External link icon.
pub static EXTERNAL_LINK: Icon = Icon {
    name: "inkling-external-link",
    view: 16.0,
    body: r#"<path d="M9.5 3H13V6.5M13 3L7.5 8.5M11.5 9V12.2C11.5 12.6 11.1 13 10.7 13H3.8C3.4 13 3 12.6 3 12.2V5.3C3 4.9 3.4 4.5 3.8 4.5H7" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Checkmark icon.
pub static CHECK: Icon = Icon {
    name: "inkling-check",
    view: 16.0,
    body: r#"<path d="M3.5 8.2L6.6 11.3L12.6 4.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Copy to clipboard icon.
pub static COPY: Icon = Icon {
    name: "inkling-copy",
    view: 16.0,
    body: r#"<rect x="5.5" y="5.5" width="7.5" height="7.5" rx="1.3" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M10.5 5.5V4.2C10.5 3.5 10 3 9.3 3H4.2C3.5 3 3 3.5 3 4.2V9.3C3 10 3.5 10.5 4.2 10.5H5.5" stroke="currentColor" stroke-width="1.3" fill="none"/>"#,
};

/// Sun (light theme) icon.
pub static SUN: Icon = Icon {
    name: "inkling-sun",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 2.2V3.5M8 12.5V13.8M2.2 8H3.5M12.5 8H13.8M3.9 3.9L4.8 4.8M11.2 11.2L12.1 12.1M12.1 3.9L11.2 4.8M4.8 11.2L3.9 12.1" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

/// Moon (dark theme) icon.
pub static MOON: Icon = Icon {
    name: "inkling-moon",
    view: 16.0,
    body: r#"<path d="M12.6 9.8C11.9 10.1 11.2 10.3 10.4 10.3C7.6 10.3 5.4 8.1 5.4 5.3C5.4 4.5 5.6 3.7 5.9 3C3.9 3.8 2.5 5.7 2.5 8C2.5 11 4.9 13.5 8 13.5C10.2 13.5 12 12 12.6 9.8Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#,
};

/// Restore / undo arrow icon.
pub static RESTORE: Icon = Icon {
    name: "inkling-restore",
    view: 16.0,
    body: r#"<path d="M4.2 6.2H10.2C11.8 6.2 13 7.4 13 9C13 10.6 11.8 11.8 10.2 11.8H6.5M4.2 6.2L6.6 3.8M4.2 6.2L6.6 8.6" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Keyboard / shortcuts icon.
pub static KEYBOARD: Icon = Icon {
    name: "inkling-keyboard",
    view: 16.0,
    body: r#"<rect x="2" y="4" width="12" height="8" rx="1.5" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M4.5 7H5.5M7.5 7H8.5M10.5 7H11.5M5.5 9.5H10.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

/// Refresh / update icon.
pub static REFRESH: Icon = Icon {
    name: "inkling-refresh",
    view: 16.0,
    body: r#"<path d="M12.8 8C12.8 10.7 10.7 12.8 8 12.8C5.8 12.8 3.9 11.3 3.4 9.2M3.2 8C3.2 5.3 5.3 3.2 8 3.2C10.2 3.2 12.1 4.7 12.6 6.8M12.8 3.5V6.8H9.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Info / About icon.
pub static INFO: Icon = Icon {
    name: "inkling-info",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 7.2V10.8" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/><circle cx="8" cy="5.2" r="0.8" fill="currentColor"/>"#,
};

/// Edit / pencil icon.
pub static EDIT: Icon = Icon {
    name: "inkling-edit",
    view: 16.0,
    body: r#"<path d="M10.8 3.2L12.8 5.2L5.6 12.4L3 13L3.6 10.4L10.8 3.2Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#,
};

/// Upload / import icon.
pub static UPLOAD: Icon = Icon {
    name: "inkling-upload",
    view: 16.0,
    body: r#"<path d="M8 10.5V3.5M8 3.5L5.2 6.3M8 3.5L10.8 6.3M3 11.5V12.5C3 12.8 3.2 13 3.5 13H12.5C12.8 13 13 12.8 13 12.5V11.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// Download / export icon.
pub static DOWNLOAD: Icon = Icon {
    name: "inkling-download",
    view: 16.0,
    body: r#"<path d="M8 3V10M8 10L5.2 7.2M8 10L10.8 7.2M3 11.5V12.5C3 12.8 3.2 13 3.5 13H12.5C12.8 13 13 12.8 13 12.5V11.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

// Every control a program can `click` or `select` through `POST /v1/commands`. The renderer
// types `data-control` as `ControlId`, so an id missing here fails tsc, and the receiver
// rejects an id missing here with 422. Keep it free of runtime imports, like shortcuts.ts.

export const namedControls = [
  // Shell
  "add",
  "add-note",
  "add-quote",
  "add-file",
  "add-screenshot",
  "add-space",
  "cancel-space",
  "dismiss-space-error",
  "settings",
  "update",
  "cancel-download",
  "minimize-window",
  "maximize-window",
  "close-window",
  // Library view
  "clear-search",
  "search-scope",
  "save-as-space",
  "delete-archive",
  "empty-state-action",
  // Item view
  "section-info",
  "section-similar",
  "close-item",
  "rename",
  "edit-note",
  "read",
  "open-pdf",
  "keep-in-space",
  "open-original",
  "show-in-folder",
  "archive",
  "restore",
  "delete",
  "play-video",
  "load-post",
  "pdf-fit",
  "close-pdf",
  // Reader
  "typeface",
  "text-size-smaller",
  "text-size-larger",
  "close-reader",
  // Note and quote editors
  "note-back",
  "note-details",
  "discard-note",
  "save-note",
  "format-bold",
  "format-italic",
  "format-link",
  "format-heading",
  "format-quote",
  "apply-link",
  "remove-link",
  "quote-back",
  "discard-quote",
  "save-quote",
  // Welcome
  "welcome-next",
  "welcome-back",
  "welcome-skip",
  // Settings
  "close-settings",
  "settings-general",
  "settings-appearance",
  "settings-library",
  "settings-extension",
  "settings-web",
  "settings-auto-import",
  "settings-updates",
  "show-welcome",
  "show-licenses",
  "licenses-back",
  "clear-license-filter",
  "appearance-sidebar",
  "appearance-grid-columns",
  "appearance-window-controls-at-rest",
  "show-library-folder",
  "export-copy",
  "restore-copy",
  "test-extension",
  "companion-background",
  "companion-wake",
  "disconnect-browsers",
  "cancel-disconnect",
  "confirm-disconnect",
  "web-access",
  "copy-pairing-link",
  "open-pairing-link",
  "sign-out-browsers",
  "cancel-sign-out",
  "confirm-sign-out",
  "remote-access",
  "copy-remote-link",
  "open-remote-link",
  "signaling-advanced",
  "signaling-server",
  "save-signaling-server",
  "default-signaling-server",
  "auto-import",
  "add-auto-import-folder",
  "update-channel",
  "automatic-updates",
  "check-for-updates",
  "download-update",
  "install-update",
  // Hosted library
  "forget-library",
] as const;

/** Controls repeated per card, toast or page; the suffix is the id `/v1/state` lists with them. */
const families = [
  // Search's browse chips: browse-<kind> (browse-note) and browse-today, -this-week, -this-month.
  "browse",
  // A filter chip's ×, by its canonical token: clear-filter-type:image, clear-filter-date:last-week.
  "clear-filter",
  "read",
  "open",
  "restore",
  "delete",
  "retry",
  "retry-card",
  "retry-row",
  "toast",
  "dismiss",
  "pdf-page",
  "remove-auto-import-folder",
] as const;

export type ControlId = (typeof namedControls)[number] | `${(typeof families)[number]}-${string}`;

const named = new Set<string>(namedControls);
const suffix = /^[\w:.-]{1,100}$/u;

export const isControlId = (value: string): value is ControlId =>
  named.has(value) ||
  families.some(
    (family) => value.startsWith(`${family}-`) && suffix.test(value.slice(family.length + 1)),
  );

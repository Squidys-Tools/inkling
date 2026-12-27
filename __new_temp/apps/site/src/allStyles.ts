// A built page carries only the style rules its own markup and scripts use (see inlineStyles.ts).
// Another page may use rules this one left out, so the router waits on the whole sheet before it
// shows one. The sheet repeats the page's rules in the same order, so adding it changes nothing
// already on screen.
let loading: Promise<void> | undefined;
// The page the rules inside this document were cut for.
const first = typeof window === "undefined" ? "" : window.location.pathname;

export function loadAllStyles(): Promise<void> {
  if (loading) return loading;
  const href = document.querySelector<HTMLMetaElement>('meta[name="inkling-styles"]')?.content;
  // In development, and on the server, the page already has the whole sheet.
  if (!href) return (loading = Promise.resolve());
  return (loading = new Promise<void>((resolve) => {
    const sheet = document.createElement("link");
    sheet.rel = "stylesheet";
    sheet.href = href;
    // Without the sheet the next page would still show, only with rules missing.
    sheet.onload = sheet.onerror = () => resolve();
    document.head.append(sheet);
  }));
}

/** Waits on the whole sheet when the router is about to show a page other than the first. */
export function stylesFor(pathname: string): Promise<void> | undefined {
  if (typeof window === "undefined" || pathname === first) return undefined;
  return loadAllStyles();
}

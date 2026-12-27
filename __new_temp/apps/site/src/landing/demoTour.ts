// Plays the real app for the visitor. The demo is same-origin, so this drives the app's own
// search box, cards and links. The words and Space match the site seed in
// apps/renderer/src/library/preview/site/seed-data.ts.
export function playDemo(frame: HTMLIFrameElement) {
  const win = frame.contentWindow as (Window & typeof globalThis) | null;
  const doc = frame.contentDocument;
  if (!win || !doc) return () => {};
  let on = true;
  const live = () => on;
  let timer = 0;
  const pause = (ms: number) =>
    new Promise<void>((done) => {
      timer = window.setTimeout(done, ms);
    });
  const click = (selector: string) => doc.querySelector<HTMLElement>(selector)?.click();
  // Only the open item's own close button: "Close window" would end the demo.
  const close = () =>
    Array.from(doc.querySelectorAll("button"))
      .find((button) => /^close$/i.test((button.getAttribute("aria-label") ?? "").trim()))
      ?.click();
  const search = (value: string) => {
    const input = doc.querySelector<HTMLInputElement>("input[type=search]");
    if (!input || input.value === value) return;
    Object.getOwnPropertyDescriptor(win.HTMLInputElement.prototype, "value")?.set?.call(
      input,
      value,
    );
    input.dispatchEvent(new win.Event("input", { bubbles: true }));
  };
  const type = async (word: string) => {
    for (let index = 1; index <= word.length && live(); index += 1) {
      search(word.slice(0, index));
      await pause(150);
    }
  };
  const roll = (top: number) => {
    const grid = Array.from(doc.querySelectorAll<HTMLElement>("main, main *, body > div *")).find(
      (element) =>
        element.scrollHeight > element.clientHeight + 300 &&
        /auto|scroll/.test(win.getComputedStyle(element).overflowY),
    );
    grid?.scrollTo({ top, behavior: "smooth" });
  };
  const steps: (() => unknown)[] = [
    () => roll(520),
    () => roll(0),
    () => type("dog"),
    () => click("article[data-item-id]"),
    close,
    () => search(""),
    () => type("garden"),
    () => search(""),
    () => click('a[href$="#/space/space-favourites"]'),
    () => click('a[href$="#/"]'),
  ];
  const rest = [2000, 900, 2000, 2600, 700, 900, 2200, 900, 2600, 1600];

  void (async () => {
    close();
    search("");
    await pause(900);
    for (let index = 0; live(); index = (index + 1) % steps.length) {
      await steps[index]?.();
      await pause(rest[index] ?? 1000);
    }
  })();
  return () => {
    on = false;
    clearTimeout(timer);
  };
}

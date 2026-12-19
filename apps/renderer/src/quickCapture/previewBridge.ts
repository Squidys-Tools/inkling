import type { QuickCaptureBridge, QuickCaptureClip } from "@inkling/contracts/quick-capture";
import picture from "../library/preview/seed-demo/seed-demo-arashiyama.jpg";

const clips: Record<string, QuickCaptureClip> = {
  link: { kind: "link", url: "https://www.are.na/blog/the-library-is-a-garden" },
  text: {
    kind: "text",
    text: "The best way to keep a thought is to write it down where you will find it again.",
  },
  image: { kind: "image", thumbnail: picture },
  empty: { kind: "empty" },
};

/** Opens the panel on `#link`, `#text`, `#image` or `#empty`, and pretends each save works. */
export function previewBridge(): QuickCaptureBridge {
  return {
    platform: /Macintosh/.test(navigator.userAgent) ? "darwin" : "win32",
    onOpen: (listener) => {
      const open = () => listener(clips[location.hash.slice(1)] ?? clips.link!);
      queueMicrotask(open);
      window.addEventListener("hashchange", open);
      return () => window.removeEventListener("hashchange", open);
    },
    shown: () => {},
    save: () => new Promise((resolve) => setTimeout(() => resolve({ status: "saved" }), 300)),
    dismiss: () => {},
    onAction: () => () => {},
    answerWindowState: () => () => {},
  };
}

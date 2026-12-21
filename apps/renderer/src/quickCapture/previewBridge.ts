import {
  clipLine,
  linkLine,
  type QuickCaptureBridge,
  type QuickCaptureClip,
} from "@inkling/contracts/quick-capture";
import picture from "../library/preview/seed-demo/seed-demo-arashiyama.jpg";

const clips: Record<string, QuickCaptureClip> = {
  link: {
    kind: "link",
    url: linkLine(
      "https://www.are.na/blog/notes-on-keeping-things-libraries-memory-and-the-art-of-finding-again",
    ),
  },
  text: {
    kind: "text",
    text: clipLine(
      "The best way to keep a thought is to write it down where you will find it again. A library is not a place to put things away; it is a place to come back to, and the coming back is the whole point of it.",
    ),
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

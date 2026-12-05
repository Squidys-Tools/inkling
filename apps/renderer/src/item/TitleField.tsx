import * as stylex from "@stylexjs/stylex";
import { useLayoutEffect, useRef, useState } from "react";
import { color, font, motion, radius, space } from "@inkling/ui/tokens.stylex";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import { fitsTitleEdit, nameEnd, singleLine } from "./titleEdit.ts";

// Keep a filename's date and time together in both the title and its editor.
function keepNumbersTogether(title: string) {
  const parts = title
    .split(/(\d+(?:-\d+)+)/u)
    .map((text, at) => ({ text, id: `${at}:${text}`, number: at % 2 === 1 }));
  return parts.map(({ text, id, number }) =>
    number ? (
      <span key={id} {...stylex.props(styles.nowrap)}>
        {text}
      </span>
    ) : (
      text
    ),
  );
}

function selectRange(field: HTMLElement, start: number, end: number) {
  const walker = document.createTreeWalker(field, NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  range.selectNodeContents(field);
  let offset = 0;
  let started = false;
  while (walker.nextNode()) {
    const node = walker.currentNode;
    const next = offset + (node.textContent?.length ?? 0);
    if (!started && start <= next) {
      range.setStart(node, start - offset);
      started = true;
    }
    if (end <= next) {
      range.setEnd(node, end - offset);
      break;
    }
    offset = next;
  }
  window.getSelection()?.removeAllRanges();
  window.getSelection()?.addRange(range);
}

function selectionOffsets(field: HTMLElement) {
  const selection = window.getSelection();
  if (!selection?.rangeCount) return [0, 0];
  const range = selection.getRangeAt(0);
  if (!field.contains(range.commonAncestorContainer)) return [0, 0];
  const before = range.cloneRange();
  before.selectNodeContents(field);
  before.setEnd(range.startContainer, range.startOffset);
  const start = before.toString().length;
  return [start, start + range.toString().length];
}

function TitleEditor({ title, finish }: { title: string; finish: (value: string | null) => void }) {
  const field = useRef<HTMLSpanElement>(null);
  const settled = useRef(false);
  const animation = useRef<Animation | null>(null);
  const pendingFinish = useRef<(() => void) | null>(null);
  const settle = (save: boolean) => {
    if (settled.current) return;
    settled.current = true;
    const element = field.current;
    const value = save ? singleLine(element?.textContent ?? "").trim() : null;
    const complete = () => {
      if (!pendingFinish.current) return;
      pendingFinish.current = null;
      finish(value);
    };
    pendingFinish.current = complete;
    if (!element || matchMedia("(prefers-reduced-motion: reduce)").matches) {
      complete();
      return;
    }
    const current = getComputedStyle(element);
    const from = { opacity: current.opacity, transform: current.transform };
    animation.current?.cancel();
    element.contentEditable = "false";
    const exit = element.animate([from, { opacity: 0.25, transform: "scale(0.985)" }], {
      duration: parseFloat(current.transitionDuration) * 1000,
      easing: current.transitionTimingFunction,
      fill: "forwards",
    });
    animation.current = exit;
    void exit.finished.then(complete, complete);
  };
  useLayoutEffect(() => {
    const element = field.current;
    if (!element) return;
    element.focus();
    selectRange(element, 0, nameEnd(title));
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
      const timing = getComputedStyle(element);
      animation.current = element.animate(
        [
          { opacity: 0.4, transform: "scale(0.985)" },
          { opacity: 1, transform: "none" },
        ],
        {
          duration: parseFloat(timing.transitionDuration) * 1000,
          easing: timing.transitionTimingFunction,
        },
      );
    }
    const snapshot = () => ({
      nodes: [...element.childNodes].map((node) => node.cloneNode(true)),
      offsets: selectionOffsets(element),
    });
    const edit = { previous: snapshot(), composing: false };
    const beforeInput = (event: InputEvent) => {
      if (edit.composing || event.isComposing) return;
      edit.previous = snapshot();
      const [start, end] = edit.previous.offsets;
      const length = element.textContent?.length ?? 0;
      if (event.data !== null && !fitsTitleEdit(length, start, end, event.data))
        event.preventDefault();
    };
    const input = (event?: Event) => {
      if (edit.composing || (event instanceof InputEvent && event.isComposing)) return;
      const value = element.textContent ?? "";
      const clean = singleLine(value);
      if (clean.length > 500) {
        element.replaceChildren(...edit.previous.nodes.map((node) => node.cloneNode(true)));
        selectRange(element, edit.previous.offsets[0], edit.previous.offsets[1]);
      } else if (clean !== value) {
        element.textContent = clean;
        selectRange(element, clean.length, clean.length);
      }
      edit.previous = snapshot();
    };
    const startComposition = () => {
      edit.previous = snapshot();
      edit.composing = true;
    };
    const endComposition = () => {
      edit.composing = false;
      input();
    };
    element.addEventListener("beforeinput", beforeInput);
    element.addEventListener("input", input);
    element.addEventListener("compositionstart", startComposition);
    element.addEventListener("compositionend", endComposition);
    return () => {
      animation.current?.cancel();
      // Leaving the item mid-exit must not strand a committed edit.
      pendingFinish.current?.();
      element.removeEventListener("beforeinput", beforeInput);
      element.removeEventListener("input", input);
      element.removeEventListener("compositionstart", startComposition);
      element.removeEventListener("compositionend", endComposition);
    };
  }, [title]);
  return (
    <span
      ref={field}
      role="textbox"
      aria-label="Title"
      aria-multiline={false}
      contentEditable="plaintext-only"
      suppressContentEditableWarning
      spellCheck={false}
      onBlur={() => settle(true)}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return;
        if (event.key !== "Enter" && event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        settle(event.key === "Enter");
      }}
      onPaste={(event) => {
        event.preventDefault();
        const selection = window.getSelection();
        if (!selection?.rangeCount) return;
        const range = selection.getRangeAt(0);
        if (!event.currentTarget.contains(range.commonAncestorContainer)) return;
        const length = event.currentTarget.textContent?.length ?? 0;
        const available = Math.max(0, 500 - length + selection.toString().length);
        const pasted = singleLine(event.clipboardData.getData("text/plain")).slice(0, available);
        range.deleteContents();
        const text = document.createTextNode(pasted);
        range.insertNode(text);
        range.setStartAfter(text);
        range.collapse(true);
        selection.removeAllRanges();
        selection.addRange(range);
      }}
      {...stylex.props(styles.reset, styles.editor)}
    >
      {keepNumbersTogether(title)}
    </span>
  );
}

/** An inline title editor with the same wrapping and geometry as the title. */
export function TitleField({
  title,
  onRename,
}: {
  title: string;
  onRename: (title: string) => void;
}) {
  // Keep the editing session's initial text stable across background refetches.
  const [editing, setEditing] = useState<string | null>(null);
  return (
    <h2 {...stylex.props(styles.title)}>
      <ScrollArea
        // A finished edit or another title starts scrolled to the top.
        key={editing === null ? title : "editing"}
        style={[styles.scroll, editing !== null && styles.scrollEditing]}
        viewportStyle={styles.viewport}
      >
        {editing !== null ? (
          <TitleEditor
            title={editing}
            finish={(value) => {
              setEditing(null);
              if (value && value !== editing) onRename(value);
            }}
          />
        ) : (
          <button
            type="button"
            title="Rename"
            data-control="rename"
            onClick={() => setEditing(title)}
            {...stylex.props(styles.reset, styles.button)}
          >
            {keepNumbersTogether(title)}
          </button>
        )}
      </ScrollArea>
    </h2>
  );
}

const styles = stylex.create({
  title: {
    margin: 0,
    fontFamily: font.display,
    fontSize: "28px",
    lineHeight: "32px",
    fontWeight: 600,
    letterSpacing: "-0.02em",
    color: color.ink,
    overflowWrap: "anywhere",
  },
  nowrap: { whiteSpace: "nowrap" },
  // The padding hangs into the gutter, so the words line up with the rest of the panel.
  scroll: {
    width: "fit-content",
    maxWidth: `calc(100% + 2 * ${space.s2})`,
    minWidth: "min(96px, 100%)",
    height: "auto",
    marginInline: `calc(-1 * ${space.s2})`,
    marginBlock: "-8px",
    borderRadius: radius.control,
  },
  // The ring sits on the scroll area, so it stays put while a long title scrolls under it.
  scrollEditing: {
    backgroundColor: color.sunken,
    outline: `1px solid ${color.focusRing}`,
    outlineOffset: "-1px",
  },
  viewport: { height: "auto", maxHeight: "136px" },
  reset: {
    display: "block",
    boxSizing: "border-box",
    width: "100%",
    paddingInline: space.s2,
    paddingBlock: space.s2,
    transformOrigin: "left center",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
    borderWidth: 0,
    backgroundColor: "transparent",
    fontFamily: "inherit",
    fontSize: "inherit",
    fontWeight: "inherit",
    lineHeight: "inherit",
    letterSpacing: "inherit",
    color: "inherit",
    textAlign: "left",
  },
  button: {
    cursor: "text",
    borderRadius: radius.control,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "-2px",
  },
  editor: {
    minHeight: "46px",
    borderRadius: radius.control,
    backgroundColor: color.sunken,
    outline: "none",
    whiteSpace: "pre-wrap",
    "::selection": {
      backgroundColor: color.selection,
      color: color.inkStrong,
    },
  },
});

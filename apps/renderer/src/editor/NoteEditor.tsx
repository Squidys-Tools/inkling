import { ChevronLeftIcon, Icon, InfoIcon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { isWebUrl } from "inkling-library-core/web/url";
import { Button, IconButton } from "inkling-ui";
import { EditorContent, useEditor } from "@tiptap/react";
import { useLayoutEffect, useRef, useState } from "react";
import { controlsOnRight, platform } from "../desktop.ts";
import { errorMessage } from "../library/errors.ts";
import { registerWritingFont } from "../reader/fonts.ts";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import { confirm } from "../shell/confirm.ts";
import {
  applyBlock,
  LinkPopover,
  normalizeNoteBody,
  noteChanges,
  SelectionBubble,
  SlashHint,
  SlashMenu,
  slashBlocks,
  useFormatState,
} from "inkling-editor";
import { className, extensions, styles } from "./noteEditorStyles.ts";

// This module loads with the first editor, so the writing face loads with it.
registerWritingFont();

/** What the editor hands its page when the user saves. */
type NoteDraft = { markdown: string; text: string };

const saveKeys = `${platform === "darwin" ? "⌘" : "Ctrl"} ↵ saves · Esc discards`;

export const confirmDiscard = () =>
  confirm({
    message: "Discard your changes to this note?",
    confirmLabel: "Discard",
    destructive: true,
  });

/**
 * A note as a page: its title, then its text, edited in place. Nothing is
 * written until Save, and the page stays open after it; `onChange` reports each
 * edit so the page can keep or guard the draft.
 */
export function NoteEditor({
  title,
  meta = [],
  initialMarkdown,
  placeholder,
  saveLabel,
  onSave,
  onCancel,
  onDetails,
  onChange,
}: {
  /** null for a note not saved yet. */
  title: string | null;
  meta?: readonly string[];
  initialMarkdown: string;
  placeholder: string;
  saveLabel: string;
  /** Rejects with the library's message, which the editor shows. */
  onSave: (draft: NoteDraft) => Promise<void>;
  onCancel: () => void;
  onDetails?: () => void;
  /** `changed` compares with the last saved text as the editor writes it, so undoing every edit reads as unchanged. */
  onChange?: (markdown: string, changed: boolean) => void;
}) {
  const [saving, setSaving] = useState(false);
  // A second Ctrl+Enter can land before `saving` re-renders; marking the note saved then would drop its draft.
  const busy = useRef(false);
  // A note not saved yet is unsaved from its first word, a restored draft included.
  const [dirty, setDirty] = useState(
    () => title === null && normalizeNoteBody(initialMarkdown) !== "",
  );
  const [error, setError] = useState<string | null>(null);
  const [linkDraft, setLinkDraft] = useState<string | null>(null);
  const [scrolled, setScrolled] = useState(false);
  const [origin, setOrigin] = useState<HTMLDivElement | null>(null);
  const [slashCursor, setSlashCursor] = useState({ key: "", index: 0 });
  const [dismissed, setDismissed] = useState<number | null>(null);
  const [changes] = useState(() => noteChanges(title === null ? "" : null));
  // The editor's key handler is fixed when it is created; this follows each render.
  const keys = useRef<(event: KeyboardEvent) => boolean>(() => false);
  const editor = useEditor({
    extensions,
    content: initialMarkdown,
    contentType: "markdown",
    autofocus: "end",
    editorProps: {
      attributes: {
        class: className(styles.content),
        role: "textbox",
        "aria-label": "Note",
        "aria-multiline": "true",
      },
      handleKeyDown: (_view, event) => keys.current(event),
    },
    onUpdate: (event) => {
      const { markdown, changed } = changes.update(event);
      setDirty(changed);
      onChange?.(markdown, changed);
    },
  });
  const state = useFormatState(editor);

  const slash = state.slash && state.slash.from !== dismissed ? state.slash : null;
  if (!state.slash && dismissed !== null) setDismissed(null);
  const options = slash ? slashBlocks(slash.query) : [];
  const slashKey = slash ? `${slash.from}:${slash.query}` : "";
  const active = slashCursor.key === slashKey ? slashCursor.index : 0;
  const menuOpen = slash !== null && options.length > 0;

  async function save() {
    if (busy.current) return;
    const markdown = normalizeNoteBody(editor.getMarkdown());
    if (!markdown) {
      setError("A note needs some text before it can be saved.");
      return;
    }
    busy.current = true;
    setSaving(true);
    setError(null);
    try {
      await onSave({ markdown, text: editor.getText().trim() });
      // Typing that landed during the save stays unsaved.
      changes.save(markdown);
      const current = normalizeNoteBody(editor.getMarkdown());
      setDirty(current !== markdown);
      onChange?.(current, current !== markdown);
    } catch (saveError) {
      setError(errorMessage(saveError));
    } finally {
      busy.current = false;
      setSaving(false);
    }
  }

  async function discard() {
    if (!dirty || !(await confirmDiscard())) return;
    editor.commands.setContent(changes.opening() ?? initialMarkdown, {
      contentType: "markdown",
      emitUpdate: true,
    });
    editor.commands.focus("end");
    setError(null);
  }

  const onKey = (event: KeyboardEvent) => {
    if (menuOpen && slash) {
      const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
      if (step !== 0) {
        setSlashCursor({ key: slashKey, index: (active + step + options.length) % options.length });
        return true;
      }
      const picked = options[active];
      if ((event.key === "Enter" || event.key === "Tab") && picked) {
        applyBlock(editor, slash, picked);
        return true;
      }
      if (event.key === "Escape") {
        setDismissed(slash.from);
        return true;
      }
    }
    // An Escape typed in the editor does not reach the page's window listener, so it is
    // handled here, and stops so the confirm it opens does not see it and close again.
    if (event.key === "Escape") {
      event.stopPropagation();
      if (dirty) void discard();
      else onCancel();
      return true;
    }
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
      void save();
      return true;
    }
    return false;
  };

  useLayoutEffect(() => {
    keys.current = onKey;
  });

  const applyLink = () => {
    const href = (linkDraft ?? "").trim();
    // The link opens in the user's browser, so `javascript:` and data URLs never reach the Markdown.
    if (!isWebUrl(href)) return;
    editor.chain().focus().extendMarkRange("link").setLink({ href }).run();
    setLinkDraft(null);
  };
  const metaLine = [...meta, ...(state.words > 0 ? [`${state.words} words`] : [])];

  return (
    <div data-escape-scope {...stylex.props(styles.page)}>
      <div
        {...stylex.props(
          styles.bar,
          scrolled && styles.barScrolled,
          controlsOnRight && styles.clearControls,
        )}
      >
        <IconButton
          data-control="note-back"
          label="Back"
          icon={<Icon icon={ChevronLeftIcon} size={18} />}
          onClick={onCancel}
        />
        <span {...stylex.props(styles.grow)} />
        {onDetails && (
          <IconButton
            data-control="note-details"
            label="Details"
            icon={<Icon icon={InfoIcon} size={18} />}
            onClick={onDetails}
          />
        )}
      </div>
      <ScrollArea
        trackStyle={styles.track}
        onScroll={(event) => setScrolled(event.currentTarget.scrollTop > 0)}
      >
        <div {...stylex.props(styles.column)}>
          <h1 {...stylex.props(styles.title, title === null && styles.titleNew)}>
            {title ?? "New note"}
          </h1>
          {metaLine.length > 0 && (
            <p {...stylex.props(styles.meta)}>
              {metaLine.map((part, index) => (
                <span key={part} {...stylex.props(styles.metaPart)}>
                  {index > 0 && <span aria-hidden="true" {...stylex.props(styles.dot)} />}
                  {part}
                </span>
              ))}
            </p>
          )}
          <div ref={setOrigin} {...stylex.props(styles.surface)}>
            {state.empty && (
              <p aria-hidden="true" {...stylex.props(styles.placeholder)}>
                {placeholder}
              </p>
            )}
            <EditorContent editor={editor} />
            {origin && state.focused && state.emptyLine && !state.empty && !menuOpen && (
              <SlashHint editor={editor} origin={origin} />
            )}
            {origin && menuOpen && slash && (
              <SlashMenu
                editor={editor}
                slash={slash}
                options={options}
                active={active}
                origin={origin}
                onPick={(block) => applyBlock(editor, slash, block)}
              />
            )}
            {origin && ((state.hasSelection && state.focused) || linkDraft !== null) && (
              <SelectionBubble
                editor={editor}
                state={state}
                origin={origin}
                onLink={() => {
                  const current: unknown = editor.getAttributes("link").href;
                  setLinkDraft(typeof current === "string" ? current : "");
                }}
              >
                {linkDraft !== null && (
                  <LinkPopover
                    draft={linkDraft}
                    canRemove={state.link}
                    onDraftChange={(draft) => {
                      setLinkDraft(draft);
                      if (draft === null) editor.commands.focus();
                    }}
                    onApply={applyLink}
                    onRemove={() => {
                      editor.chain().focus().extendMarkRange("link").unsetLink().run();
                      setLinkDraft(null);
                    }}
                  />
                )}
              </SelectionBubble>
            )}
          </div>
        </div>
      </ScrollArea>
      {(dirty || error) && (
        <p
          role={error ? "alert" : "status"}
          {...stylex.props(styles.status, error !== null && styles.error)}
        >
          {error ?? (
            <>
              <span aria-hidden="true" {...stylex.props(styles.editedDot)} />
              Edited<span {...stylex.props(styles.keys)}>{saveKeys}</span>
            </>
          )}
        </p>
      )}
      {dirty && (
        <div {...stylex.props(styles.actions)}>
          <Button data-control="discard-note" style={styles.pill} onClick={() => void discard()}>
            Discard
          </Button>
          <Button
            data-control="save-note"
            variant="primary"
            style={styles.pill}
            disabled={saving}
            onClick={() => void save()}
          >
            {saving ? "Saving…" : saveLabel}
          </Button>
        </div>
      )}
    </div>
  );
}

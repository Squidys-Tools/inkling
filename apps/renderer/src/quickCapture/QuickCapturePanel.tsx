import {
  type QuickCaptureBridge,
  type QuickCaptureClip,
  quickCaptureNoteLimit,
} from "@inkling/contracts/quick-capture";
import { Button, Kbd } from "@inkling/ui";
import {
  CheckIcon,
  FileTextIcon,
  Icon,
  type IconComponent,
  ImageIcon,
  LinkIcon,
} from "@inkling/ui/icons";
import { color, font, kindColor, radius, space, text } from "@inkling/ui/tokens.stylex";
import * as stylex from "@stylexjs/stylex";
import { type FormEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { clickControl } from "../shell/controls.ts";
import { readWindowState } from "../shell/readWindowState.ts";

type Phase =
  | { step: "editing" }
  | { step: "saving" }
  | { step: "saved"; existing: boolean }
  | { step: "failed"; message: string };

const tints = stylex.create({
  link: { color: kindColor.article },
  image: { color: kindColor.image },
  text: { color: kindColor.note },
});

const clipKinds: Record<
  Exclude<QuickCaptureClip["kind"], "empty">,
  { icon: IconComponent; label: string; tint: stylex.StyleXStyles; placeholder: string | null }
> = {
  link: { icon: LinkIcon, label: "Link", tint: tints.link, placeholder: null },
  image: { icon: ImageIcon, label: "Picture", tint: tints.image, placeholder: null },
  // A note keeps the person's words as its title: inkling has no note on other items yet.
  text: {
    icon: FileTextIcon,
    label: "Text",
    tint: tints.text,
    placeholder: "Add a title (optional)",
  },
};

// Long enough to read, short enough that the next keystroke after Enter is the person's own.
const savedFor = 700;

/**
 * What the global shortcut opens over any app: the clipboard in one line, a field for the
 * person's own words where the item can keep them, Enter to save and Escape to leave.
 */
export function QuickCapturePanel({ bridge }: { bridge: QuickCaptureBridge }) {
  const [clip, setClip] = useState<QuickCaptureClip | null>(null);
  const [opened, setOpened] = useState(0);
  const [note, setNote] = useState("");
  const [phase, setPhase] = useState<Phase>({ step: "editing" });
  const panel = useRef<HTMLDivElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const saveButton = useRef<HTMLButtonElement>(null);

  useEffect(
    () =>
      bridge.onOpen((next) => {
        setClip(next);
        setNote("");
        setPhase({ step: "editing" });
        setOpened((count) => count + 1);
      }),
    [bridge],
  );
  useEffect(() => {
    const stopActions = bridge.onAction((action) => {
      if (action.command === "click") clickControl(action.control);
    });
    const stopState = bridge.answerWindowState(() => readWindowState("/quick-capture"));
    return () => {
      stopActions();
      stopState();
    };
  }, [bridge]);

  // Drawn while hidden: main sizes the window to this and shows it, with the field focused.
  useLayoutEffect(() => {
    if (opened === 0 || !panel.current || !form.current) return;
    (field.current ?? saveButton.current)?.focus();
    // The rows' own heights and the border, not the frame, which fills whatever window it is in.
    const rows = [...form.current.children].reduce(
      (sum, row) => sum + row.getBoundingClientRect().height,
      0,
    );
    bridge.shown(rows + panel.current.offsetHeight - panel.current.clientHeight);
  }, [bridge, opened]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      bridge.dismiss();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [bridge]);

  useEffect(() => {
    if (phase.step !== "saved") return;
    const timer = setTimeout(() => bridge.dismiss(), savedFor);
    return () => clearTimeout(timer);
  }, [bridge, phase]);

  if (!clip) return null;
  const kind = clip.kind === "empty" ? null : clipKinds[clip.kind];
  const placeholder = kind ? kind.placeholder : "Write a quick note";
  const canSave = clip.kind !== "empty" || note.trim().length > 0;
  const busy = phase.step === "saving" || phase.step === "saved";

  const save = async () => {
    if (!canSave || busy) return;
    setPhase({ step: "saving" });
    const result = await bridge.save(note).catch(() => ({
      status: "failed" as const,
      message: "The capture could not be saved.",
    }));
    setPhase(
      result.status === "failed"
        ? { step: "failed", message: result.message }
        : { step: "saved", existing: result.status === "existing" },
    );
  };
  // Enter in the field or on Save submits; `busy` keeps a held Enter from saving twice.
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    void save();
  };

  return (
    <div
      ref={panel}
      role="dialog"
      aria-modal="true"
      aria-label="Quick capture"
      {...stylex.props(styles.panel)}
    >
      <form ref={form} onSubmit={onSubmit} {...stylex.props(styles.form)}>
        {clip.kind !== "empty" && kind && (
          <div {...stylex.props(styles.clip)}>
            {clip.kind === "image" ? (
              <img src={clip.thumbnail} alt="" {...stylex.props(styles.thumbnail)} />
            ) : (
              <span aria-hidden="true" {...stylex.props(styles.badge, kind.tint)}>
                <Icon icon={kind.icon} size={16} />
              </span>
            )}
            <span {...stylex.props(styles.clipText)}>
              <span {...stylex.props(styles.clipLabel)}>{kind.label} from your clipboard</span>
              {clip.kind !== "image" && (
                <span {...stylex.props(clip.kind === "link" ? styles.clipLink : styles.clipText2)}>
                  {clip.kind === "link" ? clip.url : `“${clip.text}”`}
                </span>
              )}
            </span>
          </div>
        )}
        {placeholder && (
          <input
            ref={field}
            aria-label={kind ? "Title" : "Note"}
            placeholder={placeholder}
            value={note}
            maxLength={quickCaptureNoteLimit}
            disabled={busy}
            spellCheck
            onChange={(event) => setNote(event.target.value)}
            {...stylex.props(styles.field, kind && styles.fieldUnderClip)}
          />
        )}
        <div {...stylex.props(styles.footer)}>
          <p
            role="status"
            {...stylex.props(styles.status, phase.step === "failed" && styles.failed)}
          >
            {phase.step === "saved" ? (
              <span {...stylex.props(styles.saved)}>
                <Icon icon={CheckIcon} size={14} />
                {phase.existing ? "Already in your library" : "Saved to your library"}
              </span>
            ) : phase.step === "failed" ? (
              `Couldn’t save this yet. ${phase.message}`
            ) : null}
          </p>
          {phase.step !== "saved" && (
            <>
              <Button
                aria-label="Close"
                data-control="quick-capture-dismiss"
                onClick={() => bridge.dismiss()}
              >
                Close
                <Kbd>Esc</Kbd>
              </Button>
              <Button
                ref={saveButton}
                type="submit"
                variant="primary"
                aria-label="Save"
                data-control="quick-capture-save"
                disabled={!canSave || busy}
              >
                Save
                <span aria-hidden="true" {...stylex.props(styles.enter)}>
                  ↵
                </span>
              </Button>
            </>
          )}
        </div>
      </form>
    </div>
  );
}

const styles = stylex.create({
  // Fills the window, so a window a frame taller than the panel never shows bare black.
  panel: {
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    minHeight: "100vh",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.borderStrong,
    backgroundColor: color.surface,
    fontFamily: font.body,
    color: color.ink,
  },
  form: { display: "flex", flex: "1 1 auto", flexDirection: "column" },
  clip: {
    display: "flex",
    alignItems: "center",
    gap: space.s3,
    minWidth: 0,
    paddingInline: space.s4,
    paddingTop: space.s4,
    paddingBottom: space.s3,
  },
  badge: {
    display: "grid",
    flexShrink: 0,
    placeItems: "center",
    width: "32px",
    height: "32px",
    borderRadius: radius.control,
    backgroundColor: color.raised,
  },
  thumbnail: {
    flexShrink: 0,
    height: "48px",
    maxWidth: "96px",
    objectFit: "cover",
    borderRadius: radius.control,
    backgroundColor: color.raised,
  },
  clipText: { display: "flex", flexDirection: "column", gap: "2px", minWidth: 0 },
  clipLabel: { fontSize: text.xs, color: color.muted },
  clipText2: {
    display: "-webkit-box",
    overflow: "hidden",
    fontSize: text.md,
    lineHeight: "18px",
    color: color.inkSoft,
    overflowWrap: "anywhere",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 2,
  },
  // Main already cut a long link in the middle, so its host and its end both show.
  clipLink: {
    overflow: "hidden",
    fontFamily: font.mono,
    fontSize: text.sm,
    lineHeight: "18px",
    color: color.inkSoft,
    whiteSpace: "nowrap",
  },
  field: {
    boxSizing: "border-box",
    width: "100%",
    height: "52px",
    margin: 0,
    paddingInline: space.s4,
    borderWidth: 0,
    backgroundColor: "transparent",
    color: color.inkStrong,
    fontFamily: font.body,
    fontSize: text.lg,
    outline: "none",
    "::placeholder": { color: color.faint },
  },
  fieldUnderClip: {
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
  },
  footer: {
    boxSizing: "border-box",
    display: "flex",
    alignItems: "center",
    minHeight: "49px",
    marginTop: "auto",
    gap: space.s3,
    paddingInline: space.s4,
    paddingBlock: space.s2,
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
    backgroundColor: color.sunken,
  },
  status: {
    display: "flex",
    flex: "1 1 auto",
    alignItems: "center",
    gap: space.s2,
    minWidth: 0,
    margin: 0,
    overflow: "hidden",
    fontSize: text.sm,
    color: color.muted,
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  failed: { color: color.danger },
  saved: {
    display: "inline-flex",
    alignItems: "center",
    gap: space.s2,
    color: color.successStrong,
  },
  enter: { fontSize: text.sm, opacity: 0.7 },
});

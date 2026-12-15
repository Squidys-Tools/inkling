import type { ControlId } from "@inkling/contracts/controls";
import type { Space } from "@inkling/contracts";
import * as stylex from "@stylexjs/stylex";
import { Button } from "@inkling/ui";
import {
  ArchiveIcon,
  BookmarkIcon,
  ExternalLinkIcon,
  FolderIcon,
  Icon,
  TrashIcon,
  UndoIcon,
  type IconComponent,
} from "@inkling/ui/icons";
import { color, space, text } from "@inkling/ui/tokens.stylex";
import type { MouseEvent } from "react";
import { desktop } from "../desktop.ts";
import { reportActionError } from "../cards/actionError.ts";
import { errorMessage } from "../library/errors.ts";
import { hostname } from "../library/assets.ts";
import { menuPoint, showContextMenu } from "../menu/contextMenu.tsx";
import type { DescribedItem } from "./model.ts";

const glyphs = {
  space: BookmarkIcon,
  open: ExternalLinkIcon,
  folder: FolderIcon,
  archive: ArchiveIcon,
  restore: UndoIcon,
  delete: TrashIcon,
};

/** A short word on the bar; the full action stays its accessible name and tooltip. */
function Action({
  control,
  label,
  word,
  glyph,
  style,
  onClick,
}: {
  control: ControlId;
  label: string;
  word: string;
  glyph: IconComponent;
  style?: stylex.StyleXStyles;
  onClick: (event: MouseEvent<HTMLButtonElement>) => void;
}) {
  return (
    <Button
      aria-label={label}
      title={label}
      data-control={control}
      icon={<Icon icon={glyph} size={15} strokeWidth={1.8} />}
      style={[styles.button, style]}
      onClick={onClick}
    >
      {word}
    </Button>
  );
}

/** The item's actions: file in a Space, open the original, show the file, archive or restore, delete. */
export function ActionBar({
  item,
  spaces,
  memberOf,
  onToggleSpace,
  onArchive,
  onRestore,
  onDelete,
}: {
  item: DescribedItem;
  spaces: readonly Space[];
  memberOf: readonly string[];
  onToggleSpace: (spaceId: string, filed: boolean) => void;
  onArchive: () => void;
  onRestore: () => void;
  onDelete: () => void;
}) {
  const url = item.webUrl;
  const openLabel = `Open ${hostname(url) ?? "original"}`;
  // Filing in and taking out happen in one menu, so each Space offers whichever applies.
  const chooseSpace = async (point: { x: number; y: number }) => {
    const chosen = await showContextMenu(
      spaces.map((option) => ({
        type: "item" as const,
        id: option.id,
        label: memberOf.includes(option.id)
          ? `Remove from ${option.name}`
          : `Add to ${option.name}`,
      })),
      point,
    );
    if (chosen) onToggleSpace(chosen, !memberOf.includes(chosen));
  };

  return (
    <footer {...stylex.props(styles.bar)}>
      {!item.archived && spaces.length > 0 && (
        <Action
          control="keep-in-space"
          label="Keep in a Space"
          word="Space"
          glyph={glyphs.space}
          onClick={(event) => void chooseSpace(menuPoint(event))}
        />
      )}
      {url && (
        <Action
          control="open-original"
          label={openLabel}
          word="Open"
          glyph={glyphs.open}
          onClick={() =>
            desktop
              ? void desktop.openExternal(url)
              : window.open(url, "_blank", "noopener,noreferrer")
          }
        />
      )}
      {desktop && item.hasFile && (
        <Action
          control="show-in-folder"
          label="Show in folder"
          word="Folder"
          glyph={glyphs.folder}
          onClick={() =>
            void desktop
              ?.showItemInFolder(item.id)
              .catch((error: unknown) =>
                reportActionError(`Couldn’t show this file: ${errorMessage(error)}`),
              )
          }
        />
      )}
      {item.archived ? (
        <>
          <Action
            control="restore"
            label="Restore to library"
            word="Restore"
            glyph={glyphs.restore}
            onClick={onRestore}
          />
          <Action
            control="delete"
            label="Delete permanently"
            word="Delete"
            glyph={glyphs.delete}
            style={[styles.end, styles.danger]}
            onClick={onDelete}
          />
        </>
      ) : (
        <Action
          control="archive"
          label="Archive"
          word="Archive"
          glyph={glyphs.archive}
          style={styles.end}
          onClick={onArchive}
        />
      )}
    </footer>
  );
}

const styles = stylex.create({
  bar: {
    position: "relative",
    flexShrink: 0,
    display: "flex",
    alignItems: "center",
    height: "44px",
    marginTop: space.s3,
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
  },
  button: {
    gap: "6px",
    height: "28px",
    paddingInline: "6px",
    fontSize: text.sm,
    color: { default: color.muted, ":hover": color.ink },
    // The end words line up with the panel's text, and their hover wash reaches into the gutter.
    // Four labeled actions only just fit the 320px panel, so keep these tight.
    marginLeft: { default: 0, ":first-child": "-6px" },
    marginRight: { default: 0, ":last-child": "-6px" },
  },
  end: { marginLeft: "auto" },
  danger: { color: { default: color.muted, ":hover": color.danger } },
});

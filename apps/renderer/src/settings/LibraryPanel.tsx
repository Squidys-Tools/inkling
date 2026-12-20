import { DownloadIcon, FolderIcon, LinkIcon, UndoIcon, UploadIcon } from "@inkling/ui/icons";
import { useQuery } from "@tanstack/react-query";
import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { type ReactNode, useRef, useState } from "react";
import { importLinksFile, lastLinkImportQuery, undoLinkImport } from "../capture/linkImport.ts";
import { errorMessage } from "../library/errors.ts";
import { notifyError } from "../notifications/toasts.ts";
import { confirm } from "../shell/confirm.ts";
import { desktop } from "../desktop.ts";
import { formatByteSize } from "../format.ts";
import {
  formatExportSummary,
  formatImportSummary,
  formatLastCopy,
  formatLastLinkImport,
} from "./format.ts";
import { KindBreakdown } from "./KindBreakdown.tsx";
import { ActionButton, CardRow, Panel, PanelBody, Section, settingsText } from "./parts.tsx";
import { useLibraryOverview, type useLibraryTransfer } from "./useLibraryTransfer.ts";

export function LibraryPanel({
  transfer,
  onClose,
}: {
  transfer: ReturnType<typeof useLibraryTransfer>;
  onClose: () => void;
}) {
  const { count, kinds, sizeBytes, lastCopy } = useLibraryOverview();
  const { busy, outcome, exportCopy, restoreCopy, showFolder } = transfer;
  const failure = (action: "export" | "import" | "folder") =>
    outcome?.action === action && "error" in outcome ? (
      <p role="alert" {...stylex.props(styles.failed)}>
        {outcome.error}
      </p>
    ) : null;

  return (
    <Panel
      title="Storage & backups"
      note="It lives in one folder on this computer. Back it up by exporting a copy, or bring an old copy back in."
      onClose={onClose}
    >
      <PanelBody>
        <div {...stylex.props(styles.overview)}>
          <div {...stylex.props(styles.headline)}>
            <div {...stylex.props(styles.figures)}>
              <p {...stylex.props(styles.count)}>
                {count === undefined
                  ? "Your library"
                  : `${count.toLocaleString()} ${count === 1 ? "thing" : "things"}`}
              </p>
              {sizeBytes !== undefined && (
                <span {...stylex.props(styles.size)}>
                  {formatByteSize(sizeBytes)} on this computer
                </span>
              )}
            </div>
            {desktop && (
              <ActionButton
                icon={FolderIcon}
                data-control="show-library-folder"
                onClick={showFolder}
              >
                Show in folder
              </ActionButton>
            )}
          </div>
          <KindBreakdown kinds={kinds} />
        </div>
        {failure("folder")}
        <Section label="Backups">
          <CardRow
            title="Export a copy"
            description="A dated folder with the database, every file, and a manifest. Keep it on another drive."
            action={
              <ActionButton
                icon={DownloadIcon}
                disabled={!desktop || busy !== null}
                data-control="export-copy"
                onClick={exportCopy}
              >
                {busy === "export" ? "Exporting…" : "Export…"}
              </ActionButton>
            }
          >
            {lastCopy && <p {...stylex.props(styles.lastCopy)}>{formatLastCopy(lastCopy)}</p>}
            {!desktop && (
              <p {...stylex.props(settingsText.hint)}>Export from inkling on your computer.</p>
            )}
            {outcome?.action === "export" && "report" in outcome && (
              <Result>
                <span {...stylex.props(styles.summary)}>{formatExportSummary(outcome.report)}</span>
                <span {...stylex.props(styles.path)}>{outcome.report.directory}</span>
              </Result>
            )}
            {failure("export")}
          </CardRow>
          <CardRow
            title="Restore from an export"
            description="Adds its items, files, Piles and Trails here. Nothing already in your library gets replaced."
            action={
              <ActionButton
                icon={UploadIcon}
                disabled={!desktop || busy !== null}
                data-control="restore-copy"
                onClick={restoreCopy}
              >
                {busy === "import" ? "Restoring…" : "Restore…"}
              </ActionButton>
            }
          >
            {!desktop && (
              <p {...stylex.props(settingsText.hint)}>Restore from inkling on your computer.</p>
            )}
            {outcome?.action === "import" && "report" in outcome && (
              <Result>
                <span {...stylex.props(styles.summary)}>
                  {formatImportSummary(outcome.report)}. Search indexing continues in the
                  background.
                </span>
              </Result>
            )}
            {failure("import")}
          </CardRow>
        </Section>
        <Section label="Other apps">
          <ImportLinksRow />
          <LastImportRow />
        </Section>
      </PanelBody>
    </Panel>
  );
}

/**
 * Links saved in a browser, Pocket, Raindrop or Instapaper. Runs wherever the library opens,
 * since it sends links, not a path on this computer.
 */
function ImportLinksRow() {
  const picker = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  return (
    <CardRow
      title="Import from another app"
      description="Browser bookmarks (.html), Pocket, Raindrop or Instapaper exports (.csv), or one link per line (.txt). Pick a file or drop it on the library; links you already have are skipped."
      action={
        <ActionButton
          icon={LinkIcon}
          disabled={busy}
          data-control="import-links"
          onClick={() => picker.current?.click()}
        >
          {busy ? "Importing…" : "Choose file…"}
        </ActionButton>
      }
    >
      <input
        ref={picker}
        type="file"
        accept=".html,.htm,.csv,.txt,text/html,text/csv,text/plain"
        tabIndex={-1}
        aria-hidden="true"
        onChange={(event) => {
          const [file] = event.currentTarget.files ?? [];
          event.currentTarget.value = "";
          if (!file) return;
          setBusy(true);
          void importLinksFile(file).finally(() => setBusy(false));
        }}
        {...stylex.props(styles.fileInput)}
      />
    </CardRow>
  );
}

/** The latest import, while undo can still take some of its links back. */
function LastImportRow() {
  const last = useQuery(lastLinkImportQuery).data;
  const [busy, setBusy] = useState(false);
  if (!last) return null;
  const undo = async () => {
    const confirmed = await confirm({
      message: `Remove ${last.count.toLocaleString()} imported ${last.count === 1 ? "link" : "links"}?`,
      detail:
        last.kept > 0
          ? `The ${last.kept.toLocaleString()} you’ve renamed, moved to the Trash or added to a Pile since stay in your library.`
          : "Only the cards this import added are removed. Nothing else in your library changes.",
      confirmLabel: "Remove",
      destructive: true,
    });
    if (!confirmed) return;
    setBusy(true);
    try {
      await undoLinkImport(last.batch);
    } catch (error) {
      notifyError("Couldn’t undo the import", errorMessage(error), "link-import");
    } finally {
      setBusy(false);
    }
  };
  return (
    <CardRow
      title="Last import"
      description={formatLastLinkImport(last)}
      action={
        <ActionButton
          icon={UndoIcon}
          disabled={busy}
          data-control="undo-link-import"
          onClick={() => void undo()}
        >
          {busy ? "Removing…" : "Undo import"}
        </ActionButton>
      }
    />
  );
}

function Result({ children }: { children: ReactNode }) {
  return (
    <div role="status" aria-live="polite" {...stylex.props(styles.result)}>
      {children}
    </div>
  );
}

const styles = stylex.create({
  fileInput: { display: "none" },
  overview: {
    display: "flex",
    flexDirection: "column",
    flexShrink: 0,
    gap: space.s4,
    paddingInline: "18px",
    paddingTop: "18px",
    paddingBottom: space.s4,
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.surface,
  },
  headline: {
    display: "flex",
    alignItems: "flex-start",
    justifyContent: "space-between",
    gap: space.s3,
  },
  figures: { display: "flex", flexWrap: "wrap", alignItems: "baseline", gap: "10px", minWidth: 0 },
  count: {
    margin: 0,
    fontFamily: font.display,
    fontSize: "30px",
    lineHeight: "34px",
    fontWeight: 600,
    letterSpacing: "-0.02em",
    color: color.inkStrong,
  },
  size: { fontFamily: font.body, fontSize: "12.5px", color: color.muted },
  lastCopy: {
    margin: 0,
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
    color: color.faint,
  },
  result: {
    display: "flex",
    flexDirection: "column",
    gap: "6px",
    marginTop: space.s1,
    paddingInline: "14px",
    paddingBlock: space.s3,
    borderRadius: "10px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
  },
  summary: {
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "16px",
    fontWeight: 500,
    color: color.inkSoft,
  },
  path: {
    fontFamily: font.mono,
    fontSize: text.xs,
    lineHeight: "14px",
    overflowWrap: "anywhere",
    color: color.muted,
  },
  failed: {
    margin: 0,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "18px",
    color: color.danger,
  },
});

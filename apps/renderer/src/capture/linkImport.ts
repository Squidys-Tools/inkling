import {
  type LinkImport,
  linkImportSourceName,
  MAX_IMPORT_FILE_BYTES,
  parseLinkImport,
  recogniseLinkExport,
} from "inkling-library-core/web/link-import";
import { libraryClient } from "../library/connection.ts";
import { errorMessage } from "../library/errors.ts";
import { notify, notifyError } from "../notifications/toasts.ts";
import { libraryQuery, reread } from "../queryClient.ts";
import { confirm } from "../shell/confirm.ts";

const noticeId = "link-import";
const exportName = /\.(?:html?|csv)$/iu;

/** What the item view says an imported link came from. */
function importedFrom({ source }: LinkImport, fileName: string) {
  if (source === "bookmarks") return "Browser bookmarks";
  if (source === "csv" || source === "urls") return fileName || "A list of links";
  return linkImportSourceName[source];
}

const plural = (count: number, one: string, many = `${one}s`) =>
  `${count.toLocaleString()} ${count === 1 ? one : many}`;

/** The summary before an import: "412 links from Pocket, 3 already in your library". */
function importSummary(
  parsed: LinkImport,
  report: { added: number; existing: number; rejected: number },
) {
  const total = report.added + report.existing;
  const skipped = parsed.skipped + report.rejected;
  const carries = parsed.links.some(
    (link) => link.tags.length > 0 || link.folder.length > 0 || link.note,
  );
  return {
    message: `${plural(total, "link")} from ${linkImportSourceName[parsed.source]}${
      report.existing > 0 ? `, ${report.existing.toLocaleString()} already in your library` : ""
    }`,
    detail: [
      "Each new link becomes a card now, and its page is read in the background.",
      carries
        ? "Tags, folders and notes come along, searchable and shown under Details. No Piles or Trails are created."
        : "",
      report.existing > 0 ? "The cards you already have stay as they are." : "",
      skipped > 0
        ? `Skipped: ${plural(skipped, "entry", "entries")} that ${skipped === 1 ? "isn’t a web link or is" : "aren’t web links or are"} listed twice.`
        : "",
    ]
      .filter(Boolean)
      .join(" "),
  };
}

/** The Settings row's read of the latest import that undo can still remove links from. */
export const lastLinkImportQuery = libraryQuery(
  ["lastLinkImport"],
  (client) => client.lastLinkImport({}),
  (change) =>
    change._tag === "ItemsChanged" ||
    change._tag === "ItemsRemoved" ||
    change._tag === "SpacesChanged",
);

/** Removes an import's links, except those the user has renamed, archived or filed since. */
export async function undoLinkImport(batch: string) {
  const client = await libraryClient();
  const { removed, kept } = await client.undoLinkImport({ batch });
  reread({ queryKey: lastLinkImportQuery.queryKey });
  notify("Import undone", {
    id: noticeId,
    description: `Removed ${plural(removed.length, "link")}.${
      kept > 0 ? ` ${plural(kept, "link")} you changed since ${kept === 1 ? "stays" : "stay"}.` : ""
    }`,
  });
}

/**
 * Reads another app's export, shows what it holds, and imports it once the user agrees. The
 * new cards appear at once; their pages are read by background jobs. Undo removes them again.
 * Answers whether anything was imported.
 */
export async function importLinksFile(file: File) {
  try {
    if (file.size > MAX_IMPORT_FILE_BYTES) {
      notifyError("Couldn’t import this file", "It is too large to be a list of links.", noticeId);
      return false;
    }
    const parsed = parseLinkImport(await file.text(), file.name);
    if (!parsed || parsed.links.length === 0) {
      notifyError(
        "No links to import",
        "inkling reads bookmarks exported from a browser, Pocket, Raindrop and Instapaper exports, and text files with one link per line.",
        noticeId,
      );
      return false;
    }
    const client = await libraryClient();
    const input = { from: importedFrom(parsed, file.name), links: parsed.links };
    const preview = await client.importLinks({ ...input, dryRun: true });
    if (preview.added === 0) {
      notify("Already in your library", {
        id: noticeId,
        description: `Every link from ${linkImportSourceName[parsed.source]} is already here.`,
      });
      return false;
    }
    const summary = importSummary(parsed, preview);
    const confirmed = await confirm({
      ...summary,
      confirmLabel: `Import ${plural(preview.added, "link")}`,
    });
    if (!confirmed) return false;
    const report = await client.importLinks(input);
    const batch = report.batch;
    notify(`Imported ${plural(report.added, "link")}`, {
      id: noticeId,
      description: "Their pages are read in the background.",
      action: batch ? { label: "Undo", run: () => undoLinkImport(batch) } : undefined,
    });
    return report.added > 0;
  } catch (error) {
    notifyError("Couldn’t import these links", errorMessage(error), noticeId);
    return false;
  }
}

/**
 * Whether a dropped file is another app's export, which imports its links rather than saving
 * the file. Only a recognisable export counts: an HTML page or a spreadsheet the user means to
 * keep is saved as a file, and a list of URLs is imported only from Settings.
 */
export async function isLinkExport(file: File) {
  if (!exportName.test(file.name) || file.size > MAX_IMPORT_FILE_BYTES) return false;
  try {
    return recogniseLinkExport(await file.slice(0, 4_096).text()) !== null;
  } catch {
    return false;
  }
}

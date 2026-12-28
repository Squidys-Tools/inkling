import type { ExportReport, ImportReport, LastExport, LastLinkImport } from "inkling-library-core";
import { dayAndMonth, formatByteSize, formatNumber } from "../format.ts";

const LIBRARY_FOLDER_RE = /[\\/]+[^\\/]*$/u;

// "1 item", "3 items". Every noun counted in Settings takes a plain -s.
function countOf(count: number, noun: string, plural = `${noun}s`) {
  return `${count} ${count === 1 ? noun : plural}`;
}

export function formatExportSummary(report: ExportReport) {
  const summary = `${countOf(report.items, "item")} · ${countOf(report.assetFiles, "file")} · ${formatByteSize(report.databaseBytes + report.assetsBytes)}`;
  if (report.skippedAssets === 0) return summary;
  return `${summary} · ${countOf(report.skippedAssets, "asset")} skipped`;
}

export function formatLastCopy(copy: LastExport) {
  const date = dayAndMonth(copy.exportedAt);
  return `last copy ${date} · ${formatNumber(copy.items)} ${copy.items === 1 ? "item" : "items"}`;
}

/** "Pocket · 18 Dec · 8 links": the import undo can still take back. */
export function formatLastLinkImport(last: LastLinkImport) {
  return `${last.from} · ${dayAndMonth(last.importedAt)} · ${countOf(last.count + last.kept, "link")}`;
}

export function formatImportSummary(report: ImportReport) {
  const summary = [
    `${countOf(report.importedItems, "item")} restored`,
    `${countOf(report.importedSpaces, "Pile or Trail", "Piles and Trails")} added`,
  ];
  if (report.skippedDuplicateItems > 0) {
    summary.push(`${countOf(report.skippedDuplicateItems, "existing item")} left unchanged`);
  }
  if (report.skippedDuplicateSpaces > 0) {
    summary.push(
      `${countOf(report.skippedDuplicateSpaces, "existing Pile or Trail", "existing Piles and Trails")} left unchanged`,
    );
  }
  if (report.assetFiles > 0) {
    summary.push(`${countOf(report.assetFiles, "file")} copied`);
  }
  if (report.unverifiedAssetFiles > 0) {
    summary.push(
      `${countOf(report.unverifiedAssetFiles, "file")} from an older export could not be verified`,
    );
  }
  return summary.join(" · ");
}

/** The folder that holds the library's database, which is the library folder itself. */
export const libraryFolder = (databasePath: string) =>
  databasePath.replace(LIBRARY_FOLDER_RE, "") || databasePath;

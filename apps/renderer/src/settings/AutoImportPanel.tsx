import {
  DownloadIcon,
  DropletIcon,
  FolderIcon,
  Icon,
  PlusIcon,
  TrashIcon,
} from "@inkling/ui/icons";
import type { ScreenshotFolder, ScreenshotImportState } from "@inkling/contracts/desktop";
import { SegmentedControl } from "@inkling/ui";
import * as stylex from "@stylexjs/stylex";
import { color, font, radius, space, text } from "@inkling/ui/tokens.stylex";
import { skipToken, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { desktop } from "../desktop.ts";
import {
  ActionButton,
  Card,
  CardRow,
  EmptyState,
  Flow,
  FlowLink,
  FlowNode,
  inset,
  Panel,
  PanelBody,
  Section,
  settingsText,
} from "./parts.tsx";

const autoImportKey = ["autoImport"];
const importOptions = [
  { value: "off", label: "Off" },
  { value: "on", label: "On" },
] as const;

const folderName = (path: string) => path.split(/[\\/]/u).findLast(Boolean) ?? path;

/** The diagram's source: the one folder, or how many there are and their names. */
function source(folders: ScreenshotFolder[] | undefined) {
  if (!folders) return { title: "Your folders", detail: "…" };
  if (folders.length === 1)
    return { title: folderName(folders[0].directory), detail: folders[0].directory };
  return {
    title: `${folders.length} folders`,
    detail: folders.map((folder) => folderName(folder.directory)).join(", "),
  };
}

export function AutoImportPanel({ onClose }: { onClose: () => void }) {
  const bridge = desktop?.screenshots;
  const queryClient = useQueryClient();
  const change = useMutation({
    mutationFn: (apply: () => Promise<ScreenshotImportState>) => apply(),
    // A poll that started before the change would otherwise land after it.
    onMutate: () => queryClient.cancelQueries({ queryKey: autoImportKey }),
    onSuccess: (next) => queryClient.setQueryData(autoImportKey, next),
    onError: () => queryClient.invalidateQueries({ queryKey: autoImportKey }),
  });
  const read = useQuery({
    queryKey: autoImportKey,
    queryFn: bridge ? () => bridge.state() : skipToken,
    refetchInterval: change.isPending ? false : 2000,
  });
  const state = read.data;
  const error = change.isError
    ? "Couldn’t change auto-import. Check the folders and try again."
    : read.isError
      ? "Couldn’t read auto-import settings."
      : null;
  const busy = !state || change.isPending;
  const from = source(state?.folders);
  const only = state?.folders.length === 1;

  return (
    <Panel
      title="Auto-import"
      note="New images in the folders you pick save themselves. Only those folders are watched, and nothing is uploaded."
      onClose={onClose}
    >
      <PanelBody>
        {!bridge ? (
          <EmptyState icon={DownloadIcon} title="Auto-import needs the desktop app.">
            Open Settings in the installed app to pick folders to import from.
          </EmptyState>
        ) : (
          <>
            <Card>
              <Flow>
                <FlowNode icon={FolderIcon} title={from.title} detail={from.detail} mono />
                <FlowLink
                  tone={state?.enabled ? "success" : "muted"}
                  label={
                    state?.enabled
                      ? `watching · ${state.imported} saved this session`
                      : "off · nothing is watched"
                  }
                />
                <FlowNode icon={DropletIcon} title="inkling" detail="PNG, JPEG and WebP" strong />
              </Flow>
              <CardRow
                title="Import new images"
                description="Files already in a folder are skipped when you turn this on or add the folder."
                action={
                  <SegmentedControl
                    name="auto-import"
                    control="auto-import"
                    label="Import new images"
                    options={importOptions}
                    value={state?.enabled ? "on" : "off"}
                    disabled={busy}
                    onChange={(value) => change.mutate(() => bridge.setEnabled(value === "on"))}
                    style={[inset.capsule, inset.onCard, styles.segmented]}
                  />
                }
              >
                {/* A failed change names the folder at fault in state.message once it is read. */}
                {(state?.message ?? error) && (
                  <p role={error ? "alert" : "status"} {...stylex.props(settingsText.status)}>
                    {state?.message ?? error}
                  </p>
                )}
              </CardRow>
            </Card>
            <Section label="Folders">
              {(state?.folders ?? []).map((folder, index) => (
                <div key={folder.directory} {...stylex.props(styles.folderRow)}>
                  <div {...stylex.props(styles.folderLine)}>
                    <span title={folder.directory} {...stylex.props(styles.field)}>
                      <Icon icon={FolderIcon} size={15} />
                      <span {...stylex.props(styles.path)}>{folder.directory}</span>
                    </span>
                    <ActionButton
                      icon={TrashIcon}
                      disabled={busy || only}
                      title={
                        only ? "Keep at least one folder. Turn auto-import off to stop." : undefined
                      }
                      aria-label={`Remove ${folderName(folder.directory)}`}
                      data-control={`remove-auto-import-folder-${index}`}
                      onClick={() => change.mutate(() => bridge.removeDirectory(folder.directory))}
                    >
                      Remove
                    </ActionButton>
                  </div>
                  {folder.message && (
                    <p role="status" {...stylex.props(settingsText.hint, styles.folderStatus)}>
                      {folder.message}
                    </p>
                  )}
                </div>
              ))}
              <div {...stylex.props(styles.folderRow, styles.addRow)}>
                <ActionButton
                  icon={PlusIcon}
                  disabled={busy}
                  data-control="add-auto-import-folder"
                  onClick={() => change.mutate(() => bridge.addDirectory())}
                >
                  Add folder…
                </ActionButton>
              </div>
            </Section>
            <p {...stylex.props(settingsText.hint, styles.hint)}>
              Pick folders that only hold screenshots or images to keep, not your whole Pictures
              folder.
            </p>
          </>
        )}
      </PanelBody>
    </Panel>
  );
}

const styles = stylex.create({
  segmented: { flexShrink: 0 },
  folderRow: {
    display: "flex",
    flexDirection: "column",
    gap: space.s2,
    paddingInline: space.s4,
    paddingBlock: "14px",
    borderTopStyle: "solid",
    borderTopColor: color.border,
    borderTopWidth: { default: 1, ":first-child": 0 },
  },
  folderLine: {
    display: "flex",
    alignItems: "center",
    gap: space.s3,
  },
  addRow: { alignItems: "flex-start" },
  field: {
    display: "flex",
    flex: "1 1 auto",
    alignItems: "center",
    gap: "10px",
    minWidth: 0,
    height: "38px",
    paddingInline: space.s3,
    borderRadius: radius.control,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    backgroundColor: color.sunken,
    color: color.muted,
  },
  path: {
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: font.mono,
    fontSize: text.sm,
    color: color.inkSoft,
  },
  folderStatus: { color: color.danger, marginInline: "2px" },
  hint: { marginTop: space.s2, marginInline: "2px", color: color.faint },
});

import { ChevronRightIcon, FolderIcon, Icon, PlayIcon } from "inkling-ui/icons";
import type { ControlId } from "inkling-ui/controls";
import * as stylex from "@stylexjs/stylex";
import { color, font, motion, space, text } from "inkling-ui/tokens.stylex";
import { desktop } from "../desktop.ts";
import { servedByHost } from "../library/webHost.ts";
import { hosted } from "../remote/hosted.ts";
import { DiagnosticsSection } from "./DiagnosticsSection.tsx";
import { ActionButton, CardRow, Panel, PanelBody, Section, settingsText } from "./parts.tsx";
import { RustServiceSection } from "./RustServiceSection.tsx";
import { channelName } from "./updateModel.ts";
import { useAppUpdate } from "./useAppUpdate.ts";
import { useLibraryPlace, type useLibraryTransfer } from "./useLibraryTransfer.ts";

export function GeneralPanel({
  version,
  transfer,
  onShowBackups,
  onShowWelcome,
  onShowLicenses,
  onClose,
}: {
  version: string | null;
  transfer: ReturnType<typeof useLibraryTransfer>;
  onShowBackups: () => void;
  onShowWelcome: () => void;
  onShowLicenses: () => void;
  onClose: () => void;
}) {
  const channel = useAppUpdate().state?.channel;
  return (
    <Panel
      title="General"
      note="Where your library lives, and what inkling is made of."
      onClose={onClose}
    >
      <PanelBody>
        <Section label="Your library">
          <LibraryPlace transfer={transfer} />
          <LinkRow
            control="show-backups"
            title="Storage & backups"
            description="Export a copy to keep somewhere safe, or restore one."
            onClick={onShowBackups}
          />
        </Section>
        <Section label="About inkling">
          <CardRow
            title={version ? `inkling ${version}` : "inkling"}
            description={channel && `${channelName(channel)} channel`}
            action={
              <ActionButton icon={PlayIcon} data-control="show-welcome" onClick={onShowWelcome}>
                Show welcome
              </ActionButton>
            }
          />
          <LinkRow
            control="show-licenses"
            title="Open source licenses"
            description="The projects inkling is built on, and the terms they come with."
            onClick={onShowLicenses}
          />
        </Section>
        {desktop && <RustServiceSection service={desktop.rustService} />}
        {desktop && <DiagnosticsSection diagnostics={desktop.diagnostics} />}
      </PanelBody>
    </Panel>
  );
}

/** How much the library holds and where: its folder in the app, the computer it lives on elsewhere. */
function LibraryPlace({ transfer }: { transfer: ReturnType<typeof useLibraryTransfer> }) {
  const { count, folder } = useLibraryPlace();
  const { outcome, showFolder } = transfer;
  const things =
    count === undefined ? null : `${count.toLocaleString()} ${count === 1 ? "thing" : "things"}`;
  const preview = !desktop && !servedByHost && !hosted;
  const title = desktop
    ? things
      ? `${things} on this computer`
      : "On this computer"
    : preview
      ? things
        ? `${things} in this preview`
        : "In this preview"
      : (things ?? "Your library");
  return (
    <CardRow
      title={title}
      description={
        preview
          ? "In this browser preview, nothing is saved."
          : desktop
            ? undefined
            : "It stays on the computer that runs inkling."
      }
      action={
        desktop && (
          <ActionButton icon={FolderIcon} data-control="show-library-folder" onClick={showFolder}>
            Show in folder
          </ActionButton>
        )
      }
    >
      {folder && <p {...stylex.props(settingsText.mono, styles.folder)}>{folder}</p>}
      {outcome?.action === "folder" && "error" in outcome && (
        <p role="alert" {...stylex.props(styles.failed)}>
          {outcome.error}
        </p>
      )}
    </CardRow>
  );
}

/** A card's last row that opens another settings page. */
function LinkRow({
  control,
  title,
  description,
  onClick,
}: {
  control: ControlId;
  title: string;
  description: string;
  onClick: () => void;
}) {
  return (
    <button type="button" data-control={control} onClick={onClick} {...stylex.props(styles.link)}>
      <span {...stylex.props(styles.linkText)}>
        <span {...stylex.props(styles.linkTitle)}>{title}</span>
        <span {...stylex.props(styles.linkDescription)}>{description}</span>
      </span>
      <span aria-hidden="true" {...stylex.props(styles.chevron)}>
        <Icon icon={ChevronRightIcon} size={16} />
      </span>
    </button>
  );
}

const styles = stylex.create({
  folder: { margin: 0, overflowWrap: "anywhere" },
  failed: {
    margin: 0,
    fontFamily: font.body,
    fontSize: text.sm,
    lineHeight: "18px",
    color: color.danger,
  },
  // Its rhythm matches a CardRow's, so a card's last row lines up with the ones above it.
  link: {
    display: "flex",
    alignItems: "center",
    columnGap: space.s5,
    width: "100%",
    minHeight: "60px",
    appearance: "none",
    marginBlock: 0,
    paddingInline: space.s4,
    paddingBlock: "13px",
    borderWidth: 0,
    borderTopWidth: 1,
    borderTopStyle: "solid",
    borderTopColor: color.border,
    borderBottomLeftRadius: "inherit",
    borderBottomRightRadius: "inherit",
    backgroundColor: { default: "transparent", ":hover": color.overlayHover },
    fontFamily: font.body,
    textAlign: "start",
    cursor: "pointer",
    transitionProperty: "background-color",
    transitionDuration: motion.micro,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "-2px",
  },
  linkText: {
    display: "flex",
    flexGrow: 1,
    flexShrink: 1,
    flexBasis: "auto",
    flexDirection: "column",
    rowGap: "3px",
    minWidth: 0,
  },
  linkTitle: { fontSize: "13.5px", lineHeight: "18px", fontWeight: 500, color: color.ink },
  linkDescription: { fontSize: "12.5px", lineHeight: "17px", color: color.muted },
  chevron: { display: "inline-flex", flexShrink: 0, color: color.faint },
});

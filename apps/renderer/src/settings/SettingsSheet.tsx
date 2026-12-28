import { Dialog } from "@base-ui/react/dialog";
import { Icon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { color, font, motion, radius, space, text } from "inkling-ui/tokens.stylex";
import { useNavigate, useRouter, useSearch } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { desktop } from "../desktop.ts";
import { AppearancePanel } from "./AppearancePanel.tsx";
import { AutoImportPanel } from "./AutoImportPanel.tsx";
import { ExtensionPanel } from "./ExtensionPanel.tsx";
import { GeneralPanel } from "./GeneralPanel.tsx";
import { LibraryPanel } from "./LibraryPanel.tsx";
import { LicensesPanel } from "./LicensesPanel.tsx";
import { railSections, type SettingsSection } from "./sections.ts";
import { useLibraryTransfer } from "./useLibraryTransfer.ts";
import { UpdatesPanel } from "./UpdatesPanel.tsx";
import { AgentPanel } from "./AgentPanel.tsx";
import { WebAccessPanel } from "./WebAccessPanel.tsx";

function useAppVersion(open: boolean) {
  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    if (!open || version !== null) return;
    let current = true;
    desktop?.appVersion().then(
      (value) => current && setVersion(value),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [open, version]);
  return version;
}

/**
 * Settings as a sheet over the page under it. The open section lives in the
 * URL: opening pushes one history entry on General, switching sections
 * replaces it, and closing goes back to the page.
 */
export function SettingsSheet() {
  const router = useRouter();
  const navigate = useNavigate();
  const shown = useSearch({ from: "__root__", select: (search) => search.settings });
  const open = shown !== undefined;
  const version = useAppVersion(open);
  const transfer = useLibraryTransfer();
  const section = shown ?? "general";
  // The popup stays clickable while it fades out; a second close would step
  // back past the page, and a section click would reopen the sheet over it.
  const show = (settings: SettingsSection) => {
    if (open) void navigate({ to: ".", search: (prev) => ({ ...prev, settings }), replace: true });
  };
  const close = () => {
    if (!open) return;
    // A sheet opened by a link straight to it has no page of ours to go back to.
    if (router.history.canGoBack()) router.history.back();
    else
      void navigate({
        to: ".",
        search: (prev) => ({ ...prev, settings: undefined }),
        replace: true,
      });
  };
  const selected = section === "licenses" ? "general" : section;

  return (
    <Dialog.Root open={open} onOpenChange={(next) => !next && close()}>
      <Dialog.Portal>
        <Dialog.Backdrop {...stylex.props(styles.backdrop)} />
        <Dialog.Popup
          id="settings-sheet"
          aria-labelledby="settings-sheet-title"
          {...stylex.props(styles.sheet)}
        >
          <aside aria-label="Settings sections" {...stylex.props(styles.rail)}>
            <h1 id="settings-sheet-title" {...stylex.props(styles.heading)}>
              Settings
            </h1>
            <nav>
              <ul {...stylex.props(styles.tabs)}>
                {railSections.map(({ id, label, icon }) => (
                  <li key={id}>
                    <button
                      type="button"
                      aria-current={id === selected ? "page" : undefined}
                      data-control={`settings-${id}`}
                      onClick={() => show(id)}
                      {...stylex.props(styles.tab, id === selected && styles.tabSelected)}
                    >
                      <span
                        {...stylex.props(styles.tabIcon, id === selected && styles.tabIconSelected)}
                      >
                        <Icon icon={icon} size={15} />
                      </span>
                      {label}
                    </button>
                  </li>
                ))}
              </ul>
            </nav>
          </aside>
          {section === "general" && (
            <GeneralPanel
              version={version}
              transfer={transfer}
              onShowBackups={() => show("library")}
              onShowLicenses={() => show("licenses")}
              onShowWelcome={() => void navigate({ to: "/welcome", replace: true })}
              onClose={close}
            />
          )}
          {section === "licenses" && (
            <LicensesPanel onBack={() => show("general")} onClose={close} />
          )}
          {section === "appearance" && <AppearancePanel onClose={close} />}
          {section === "library" && <LibraryPanel transfer={transfer} onClose={close} />}
          {section === "extension" && <ExtensionPanel onClose={close} />}
          {section === "web" && <WebAccessPanel onClose={close} />}
          {section === "ai" && <AgentPanel onClose={close} />}
          {section === "auto-import" && <AutoImportPanel onClose={close} />}
          {section === "updates" && <UpdatesPanel onClose={close} />}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

const narrow = "@media (max-width: 700px)";

const styles = stylex.create({
  backdrop: {
    position: "fixed",
    inset: 0,
    zIndex: 70,
    backgroundColor: color.modalScrim,
    opacity: { default: 1, "[data-starting-style]": 0, "[data-ending-style]": 0 },
    transitionProperty: "opacity",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.enter,
  },
  sheet: {
    position: "fixed",
    inset: 0,
    marginBlock: "auto",
    marginInline: "auto",
    zIndex: 71,
    boxSizing: "border-box",
    display: "flex",
    flexDirection: { default: "row", [narrow]: "column" },
    width: {
      default: "min(1080px, calc(100vw - clamp(32px, 6vw, 96px)))",
      [narrow]: "calc(100vw - 24px)",
    },
    height: {
      default: "min(640px, calc(100vh - clamp(32px, 8vh, 80px)))",
      [narrow]: "min(720px, calc(100vh - 24px))",
    },
    overflow: "hidden",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.border,
    borderRadius: { default: radius.overlay, [narrow]: "18px" },
    backgroundColor: color.app,
    color: color.ink,
    boxShadow: `0 30px 80px ${color.shadow}`,
    outline: "none",
    opacity: { default: 1, "[data-starting-style]": 0, "[data-ending-style]": 0 },
    transform: {
      default: "translateY(0) scale(1)",
      "[data-starting-style]": "translateY(10px) scale(0.98)",
      "[data-ending-style]": "translateY(8px) scale(0.98)",
    },
    transitionProperty: "opacity, transform",
    transitionDuration: motion.layout,
    transitionTimingFunction: motion.enter,
  },
  rail: {
    display: "flex",
    flexDirection: "column",
    flexShrink: 0,
    width: { default: "232px", [narrow]: "auto" },
    minHeight: 0,
    paddingTop: { default: "22px", [narrow]: "14px" },
    paddingInline: { default: space.s3, [narrow]: "14px" },
    paddingBottom: { default: "18px", [narrow]: space.s3 },
  },
  heading: {
    marginBlock: 0,
    marginInline: 0,
    paddingTop: space.s1,
    paddingInline: "10px",
    paddingBottom: { default: "18px", [narrow]: space.s3 },
    fontFamily: font.display,
    fontSize: text.lg,
    lineHeight: "20px",
    fontWeight: 600,
    color: color.ink,
  },
  tabs: {
    display: "flex",
    flexDirection: { default: "column", [narrow]: "row" },
    flexWrap: "wrap",
    rowGap: "2px",
    columnGap: "2px",
    marginBlock: 0,
    marginInline: 0,
    paddingBlock: 0,
    paddingInline: 0,
    listStyleType: "none",
  },
  tab: {
    appearance: "none",
    display: "flex",
    alignItems: "center",
    columnGap: "10px",
    width: "100%",
    height: "32px",
    paddingBlock: 0,
    paddingInline: "10px",
    borderWidth: 0,
    borderRadius: radius.control,
    backgroundColor: { default: "transparent", ":hover": color.overlayHover },
    fontFamily: font.body,
    fontSize: "14px",
    lineHeight: "18px",
    textAlign: "left",
    whiteSpace: "nowrap",
    color: { default: color.inkSoft, ":hover": color.ink, ":focus-visible": color.ink },
    cursor: "pointer",
    transform: { default: "none", ":active": "scale(0.985)" },
    transitionProperty: "color, background-color, transform",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.enter,
    outline: { default: "none", ":focus-visible": `2px solid ${color.accent}` },
    outlineOffset: "-2px",
  },
  tabSelected: {
    fontWeight: 500,
    color: color.ink,
    backgroundColor: color.overlayActive,
    boxShadow: `inset 0 1px 0 ${color.glassEdge}`,
  },
  tabIcon: { display: "inline-flex", flexShrink: 0, color: color.muted },
  tabIconSelected: { color: color.accentStrong },
});

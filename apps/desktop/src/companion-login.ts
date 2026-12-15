import type { Platform } from "@inkling/contracts/desktop";
import { mkdir, rename, rm, writeFile } from "node:fs/promises";
import { dirname, isAbsolute, join } from "node:path";
import type { CompanionCommand } from "./companion.ts";

const windowsCompanionRunValue = "inkling companion";
const macCompanionLaunchAgentLabel = "com.inkling.library.companion";
const linuxCompanionAutostartFile = "inkling-companion.desktop";
const linuxCompanionMarker = "X-Inkling-Companion=true";

export type WindowsLoginItemSettings = {
  openAtLogin: boolean;
  path: string;
  args: string[];
  name: string;
  enabled: boolean;
};

export function windowsCompanionLoginItem(command: CompanionCommand): WindowsLoginItemSettings {
  return {
    openAtLogin: true,
    path: command.executable,
    // Electron applies CreateProcess quoting to each argument; pre-quoting reaches the child as literal quotes.
    args: [...command.arguments],
    name: windowsCompanionRunValue,
    enabled: true,
  };
}

const xmlText = (value: string) =>
  value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

/**
 * launchd receives argv as plist array entries. The binary is addressed only by
 * its absolute packaged path: if the app moves, launchd fails rather than
 * resolving another `inkling` from PATH or a shell-interpreted command line.
 */
export function macCompanionLaunchAgent(command: CompanionCommand) {
  const argumentsXml = [command.executable, ...command.arguments]
    .map((argument) => `    <string>${xmlText(argument)}</string>`)
    .join("\n");
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>${macCompanionLaunchAgentLabel}</string>
  <key>ProgramArguments</key>
  <array>
${argumentsXml}
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
  <key>ProcessType</key>
  <string>Background</string>
</dict>
</plist>
`;
}

const desktopEntryString = (value: string) =>
  value
    .replaceAll("\\", "\\\\")
    .replaceAll("\n", "\\n")
    .replaceAll("\t", "\\t")
    .replaceAll("\r", "\\r");

const desktopEntryArgument = (value: string) => {
  const execQuoted = `"${value.replaceAll("%", "%%").replace(/["`$\\]/gu, "\\$&")}"`;
  return desktopEntryString(execQuoted);
};
/** XDG autostart receives a desktop-entry command line; quoting follows its specification. */
export function linuxCompanionAutostart(command: CompanionCommand) {
  const exec = [command.executable, ...command.arguments].map(desktopEntryArgument).join(" ");
  return `[Desktop Entry]
Type=Application
Version=1.0
Name=inkling companion
Comment=Accepts captures while inkling is closed
Exec=${exec}
Terminal=false
X-GNOME-Autostart-enabled=true
${linuxCompanionMarker}
`;
}

export function companionLoginFile(
  platform: Platform,
  homeDirectory: string,
  xdgConfigHome?: string,
) {
  if (platform === "darwin")
    return join(homeDirectory, "Library", "LaunchAgents", `${macCompanionLaunchAgentLabel}.plist`);
  if (platform === "linux") {
    const configHome =
      xdgConfigHome && isAbsolute(xdgConfigHome) ? xdgConfigHome : join(homeDirectory, ".config");
    return join(configHome, "autostart", linuxCompanionAutostartFile);
  }
  return null;
}

async function writeAtomically(path: string, contents: string) {
  await mkdir(dirname(path), { recursive: true });
  const temporary = `${path}.${process.pid}.tmp`;
  try {
    await writeFile(temporary, contents, { encoding: "utf8", flag: "wx", mode: 0o600 });
    await rename(temporary, path);
  } finally {
    await rm(temporary, { force: true }).catch(() => {});
  }
}

/** Writes or removes the platform login entry. Windows uses Electron's registry API. */
export async function setCompanionLoginEntry({
  platform,
  enabled,
  command,
  homeDirectory,
  xdgConfigHome,
  setWindowsLoginItem,
}: {
  platform: Platform;
  enabled: boolean;
  command: CompanionCommand;
  homeDirectory: string;
  xdgConfigHome?: string;
  setWindowsLoginItem: (settings: WindowsLoginItemSettings) => void;
}) {
  if (platform === "win32") {
    const item = windowsCompanionLoginItem(command);
    setWindowsLoginItem(enabled ? item : { ...item, openAtLogin: false });
    return;
  }
  const file = companionLoginFile(platform, homeDirectory, xdgConfigHome);
  if (!file) throw new Error("This platform has no capture companion login entry.");
  if (!enabled) {
    await rm(file, { force: true });
    return;
  }
  await writeAtomically(
    file,
    platform === "darwin" ? macCompanionLaunchAgent(command) : linuxCompanionAutostart(command),
  );
}

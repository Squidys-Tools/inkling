import type { Platform } from "@inkling/contracts/desktop";
import { mkdir, rename, rm, writeFile } from "node:fs/promises";
import { dirname, isAbsolute, join } from "node:path";

// The names the capture companion used, kept so this entry replaces that one and
// the Windows installer's restart of it after an update starts inkling.
const windowsRunValue = "inkling companion";
const macLaunchAgentLabel = "com.inkling.library.companion";
const linuxAutostartFile = "inkling-companion.desktop";
const linuxMarker = "X-Inkling-Companion=true";

export type LoginCommand = {
  executable: string;
  arguments: string[];
};

export type WindowsLoginItemSettings = {
  openAtLogin: boolean;
  path: string;
  args: string[];
  name: string;
  enabled: boolean;
};

export function windowsLoginItem(command: LoginCommand): WindowsLoginItemSettings {
  return {
    openAtLogin: true,
    path: command.executable,
    // Electron applies CreateProcess quoting to each argument; pre-quoting reaches the child as literal quotes.
    args: [...command.arguments],
    name: windowsRunValue,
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
export function macLaunchAgent(command: LoginCommand) {
  const argumentsXml = [command.executable, ...command.arguments]
    .map((argument) => `    <string>${xmlText(argument)}</string>`)
    .join("\n");
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>${macLaunchAgentLabel}</string>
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
export function linuxAutostart(command: LoginCommand) {
  const exec = [command.executable, ...command.arguments].map(desktopEntryArgument).join(" ");
  return `[Desktop Entry]
Type=Application
Version=1.0
Name=inkling
Comment=Keeps your library running in the background
Exec=${exec}
Terminal=false
X-GNOME-Autostart-enabled=true
${linuxMarker}
`;
}

export function loginFile(platform: Platform, homeDirectory: string, xdgConfigHome?: string) {
  if (platform === "darwin")
    return join(homeDirectory, "Library", "LaunchAgents", `${macLaunchAgentLabel}.plist`);
  if (platform === "linux") {
    const configHome =
      xdgConfigHome && isAbsolute(xdgConfigHome) ? xdgConfigHome : join(homeDirectory, ".config");
    return join(configHome, "autostart", linuxAutostartFile);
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
export async function setLoginEntry({
  platform,
  enabled,
  command,
  homeDirectory,
  xdgConfigHome,
  setWindowsLoginItem,
}: {
  platform: Platform;
  enabled: boolean;
  command: LoginCommand;
  homeDirectory: string;
  xdgConfigHome?: string;
  setWindowsLoginItem: (settings: WindowsLoginItemSettings) => void;
}) {
  if (platform === "win32") {
    const item = windowsLoginItem(command);
    setWindowsLoginItem(enabled ? item : { ...item, openAtLogin: false });
    return;
  }
  const file = loginFile(platform, homeDirectory, xdgConfigHome);
  if (!file) throw new Error("This platform has no login entry.");
  if (!enabled) {
    await rm(file, { force: true });
    return;
  }
  await writeAtomically(
    file,
    platform === "darwin" ? macLaunchAgent(command) : linuxAutostart(command),
  );
}

import { expect, test } from "bun:test";
import { mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  loginFile,
  linuxAutostart,
  macLaunchAgent,
  setLoginEntry,
  windowsLoginItem,
  type LoginCommand,
} from "./login-entry.ts";

const command: LoginCommand = {
  executable: "C:\\Program Files\\inkling\\inkling.exe",
  arguments: ["--background", "--user-data-dir=C:\\Users\\A Reader\\Library With Spaces"],
};

function desktopStringValue(value: string) {
  const escapes: Record<string, string> = {
    s: " ",
    n: "\n",
    t: "\t",
    r: "\r",
    "\\": "\\",
  };
  let unescaped = "";
  for (let index = 0; index < value.length; index++) {
    if (value[index] !== "\\") {
      unescaped += value[index];
      continue;
    }
    const escape = escapes[value[index + 1]!];
    if (escape === undefined) throw new Error(`unknown desktop string escape at ${index}`);
    unescaped += escape;
    index++;
  }
  return unescaped;
}

function parseExecArguments(value: string) {
  const line = desktopStringValue(value);
  const args: string[] = [];
  let index = 0;
  while (index < line.length) {
    while (line[index] === " ") index++;
    if (index >= line.length) break;
    if (line[index] !== '"') throw new Error(`unquoted argument at ${index}`);
    index++;
    let argument = "";
    let closed = false;
    while (index < line.length) {
      const char = line[index]!;
      if (char === '"') {
        closed = true;
        index++;
        break;
      }
      if (char === "\\" && ['"', "`", "$", "\\"].includes(line[index + 1]!)) {
        argument += line[index + 1];
        index += 2;
      } else {
        if (char === "`" || char === "$" || char === "\\")
          throw new Error(`unescaped quoted special ${char} at ${index}`);
        argument += char;
        index++;
      }
    }
    if (!closed) throw new Error("unclosed quoted argument");
    args.push(argument.replaceAll("%%", "%"));
  }
  return args;
}

test("Windows login arguments stay raw for Electron's own command-line quoting", () => {
  const item = windowsLoginItem(command);
  expect(item.name).toBe("inkling companion");
  expect(item.args).toEqual(command.arguments);
});

test("the macOS LaunchAgent passes argv without a shell and fails closed if the app moves", () => {
  const plist = macLaunchAgent({
    executable: "/Applications/inkling.app/Contents/MacOS/inkling",
    arguments: ["--background", "--user-data-dir=/Users/reader/Library With Spaces & inkling"],
  });

  expect(plist).toContain("<key>RunAtLoad</key>");
  expect(plist).toContain("<string>/Applications/inkling.app/Contents/MacOS/inkling</string>");
  expect(plist).toContain(
    "<string>--user-data-dir=/Users/reader/Library With Spaces &amp; inkling</string>",
  );
  // No PATH lookup or shell recovery: a moved app is missing, never a license to run another binary.
  expect(plist).not.toContain("/bin/sh");
  expect(plist).not.toContain("PATH");
});

test("the Linux autostart entry quotes its command line and carries the cleanup marker", () => {
  const entry = linuxAutostart({
    executable: "/opt/inkling/inkling",
    arguments: ["--background", "--user-data-dir=/home/reader/Library 100%"],
  });

  expect(entry).toContain(
    'Exec="/opt/inkling/inkling" "--background" "--user-data-dir=/home/reader/Library 100%%"',
  );
  expect(entry).toContain("X-Inkling-Companion=true");

  const difficult: LoginCommand = {
    executable: "/opt/ink ling/inkling",
    arguments: [
      "--background",
      '--user-data-dir=/home/a reader/Library 100% "quoted" `tick` $dollar\\end\nnext\ttab',
    ],
  };
  const exec = linuxAutostart(difficult).match(/^Exec=(.*)$/mu)?.[1];
  expect(exec).toBeDefined();
  expect(exec).toContain("\\\\$dollar");
  expect(parseExecArguments(exec!)).toEqual([difficult.executable, ...difficult.arguments]);
});

test("Linux login cleanup honors only an absolute XDG_CONFIG_HOME", () => {
  expect(loginFile("linux", "/home/reader", "/xdg/config")).toBe(
    join("/xdg/config", "autostart", "inkling-companion.desktop"),
  );
  expect(loginFile("linux", "/home/reader", "relative/config")).toBe(
    join("/home/reader", ".config", "autostart", "inkling-companion.desktop"),
  );
  expect(loginFile("linux", "/home/reader", "")).toBe(
    join("/home/reader", ".config", "autostart", "inkling-companion.desktop"),
  );
});

test("Linux login entry writes and removals use the same absolute XDG config home", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-companion-xdg-login-"));
  try {
    const xdgConfigHome = join(root, "custom-config");
    await setLoginEntry({
      platform: "linux",
      enabled: true,
      command,
      homeDirectory: root,
      xdgConfigHome,
      setWindowsLoginItem: () => {
        throw new Error("Windows login must not be used");
      },
    });
    const file = join(xdgConfigHome, "autostart", "inkling-companion.desktop");
    await expect(readFile(file, "utf8")).resolves.toContain("X-Inkling-Companion=true");
    await expect(
      stat(join(root, ".config", "autostart", "inkling-companion.desktop")),
    ).rejects.toMatchObject({ code: "ENOENT" });

    await setLoginEntry({
      platform: "linux",
      enabled: false,
      command,
      homeDirectory: root,
      xdgConfigHome,
      setWindowsLoginItem: () => {
        throw new Error("Windows login must not be used");
      },
    });
    await expect(stat(file)).rejects.toMatchObject({ code: "ENOENT" });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("macOS and Linux login entries are written atomically and removed by platform path", async () => {
  const root = await mkdtemp(join(tmpdir(), "inkling-companion-login-"));
  try {
    for (const platform of ["darwin", "linux"] as const) {
      await setLoginEntry({
        platform,
        enabled: true,
        command,
        homeDirectory: root,
        setWindowsLoginItem: () => {
          throw new Error("Windows login must not be used");
        },
      });
      const file = loginFile(platform, root);
      if (!file) throw new Error("no login file for platform");
      expect((await stat(file)).isFile()).toBe(true);
      await expect(readFile(file, "utf8")).resolves.toContain("--background");

      await setLoginEntry({
        platform,
        enabled: false,
        command,
        homeDirectory: root,
        setWindowsLoginItem: () => {
          throw new Error("Windows login must not be used");
        },
      });
      await expect(stat(file)).rejects.toMatchObject({ code: "ENOENT" });
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

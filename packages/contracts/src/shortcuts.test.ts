import { expect, test } from "bun:test";
import {
  accelerator,
  bindingLabel,
  bindingsFor,
  globalBindingsFor,
  parseAction,
  shortcuts,
  type Command,
  type Platform,
} from "./shortcuts.ts";

const platforms: Platform[] = ["darwin", "win32", "linux"];

test("quick capture registers Control+Shift+Space on every system", () => {
  for (const platform of platforms) {
    const [binding] = globalBindingsFor("quickCapture", platform);
    expect(binding && accelerator(binding)).toBe("Control+Shift+Space");
  }
  const [mac] = globalBindingsFor("quickCapture", "darwin");
  const [windows] = globalBindingsFor("quickCapture", "win32");
  expect(mac && bindingLabel(mac, "darwin")).toBe("⌃⇧Space");
  expect(windows && bindingLabel(windows, "win32")).toBe("Ctrl+Shift+Space");
});

// A system-wide shortcut takes its keys before the window sees them.
test("no window shortcut uses the keys of a global one", () => {
  for (const platform of platforms) {
    const global = new Set(
      globalBindingsFor("quickCapture", platform).map((binding) => accelerator(binding)),
    );
    const window = (Object.keys(shortcuts) as Command[]).flatMap((command) =>
      bindingsFor(command, platform).map((binding) => accelerator(binding)),
    );
    expect(
      window.filter((keys) =>
        global.has(keys.replace("CmdOrCtrl", platform === "darwin" ? "Command" : "Control")),
      ),
    ).toEqual([]);
  }
});

test("programs can open quick capture by name", () => {
  expect(parseAction({ command: "quickCapture" })).toEqual({ command: "quickCapture" });
  expect(parseAction({ command: "quickCapture2" })).toBeNull();
});

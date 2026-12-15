import { expect, test } from "bun:test";
import {
  createQuittingHandoffRelay,
  deferActivateHandoff,
  deferArgvHandoff,
  deferOpenUrlHandoff,
  noHandoff,
  relaunchArgsForHandoff,
} from "./quitting-handoff.ts";

const customProfileBase = [
  "--enable-logging",
  "--user-data-dir=C:/scratch/library",
  "--import-inbox",
];

test("import-only handoffs coalesce into one background relaunch that keeps the custom profile", () => {
  let handoff = noHandoff;
  handoff = deferArgvHandoff(handoff, ["inkling.exe", ...customProfileBase]);
  handoff = deferArgvHandoff(handoff, ["inkling.exe", ...customProfileBase]);

  expect(handoff).toEqual({ kind: "import-only" });
  expect(relaunchArgsForHandoff(customProfileBase, handoff)).toEqual([
    "--enable-logging",
    "--user-data-dir=C:/scratch/library",
    "--import-inbox",
  ]);
});

test("a foreground handoff wins over import-only intent, whichever one arrives first", () => {
  const link = "inkling://capture?url=https%3A%2F%2Fexample.com%2F";
  let importFirst = noHandoff;
  importFirst = deferArgvHandoff(importFirst, ["inkling.exe", "--import-inbox"]);
  importFirst = deferArgvHandoff(importFirst, ["inkling.exe", link]);

  let foregroundFirst = noHandoff;
  foregroundFirst = deferArgvHandoff(foregroundFirst, ["inkling.exe"]);
  foregroundFirst = deferArgvHandoff(foregroundFirst, ["inkling.exe", "--import-inbox"]);

  for (const handoff of [importFirst, foregroundFirst]) {
    expect(handoff.kind).toBe("foreground");
    const args = relaunchArgsForHandoff(
      [".", "--user-data-dir", "C:/scratch/library", "--import-inbox"],
      handoff,
    );
    expect(args).not.toContain("--import-inbox");
    expect(args).toContain("--user-data-dir");
    expect(args).toContain("C:/scratch/library");
  }
});

test("mixed import and capture-link argv is foreground and carries each deep link once", () => {
  const first = "inkling://capture?url=https%3A%2F%2Fexample.com%2Fone";
  const second = "inkling://capture?url=https%3A%2F%2Fexample.com%2Ftwo";
  let handoff = noHandoff;
  handoff = deferArgvHandoff(handoff, ["inkling.exe", "--import-inbox", first]);
  handoff = deferArgvHandoff(handoff, ["inkling.exe", second, first]);

  expect(relaunchArgsForHandoff(["--user-data-dir=scratch", "--import-inbox"], handoff)).toEqual([
    "--user-data-dir=scratch",
    first,
    second,
  ]);
});

test("open-url and activate are foreground handoffs, and open-url carries its link", () => {
  const link = "inkling://capture?url=https%3A%2F%2Fexample.com%2F";
  let handoff = noHandoff;
  handoff = deferOpenUrlHandoff(handoff, link);
  handoff = deferArgvHandoff(handoff, ["inkling.exe", "--import-inbox"]);

  expect(relaunchArgsForHandoff([], handoff)).toEqual([link]);
  expect(relaunchArgsForHandoff([], deferActivateHandoff(noHandoff))).toEqual([]);
});

test("the relay schedules at most one relaunch", () => {
  const launches: string[][] = [];
  const relay = createQuittingHandoffRelay({
    baseArgv: ["--user-data-dir=scratch", "--import-inbox"],
    relaunch: (args) => launches.push(args),
  });
  relay.recordArgv(["inkling.exe", "--import-inbox"]);
  relay.recordArgv(["inkling.exe"]);

  expect(relay.schedule()).toBe(true);
  relay.recordArgv(["inkling.exe", "inkling://capture?url=https%3A%2F%2Flate.example%2F"]);
  expect(relay.schedule()).toBe(false);
  expect(launches).toEqual([["--user-data-dir=scratch"]]);
});

test("the relay does not relaunch when no handoff arrived during the quit", () => {
  let launches = 0;
  const relay = createQuittingHandoffRelay({
    baseArgv: ["--import-inbox"],
    relaunch: () => {
      launches++;
    },
  });

  expect(relay.schedule()).toBe(false);
  expect(launches).toBe(0);
});

test("a separate user-data value is preserved even when it looks like a relaunch-only argument", () => {
  const handoff = deferArgvHandoff(noHandoff, ["inkling.exe"]);
  expect(
    relaunchArgsForHandoff(
      ["--user-data-dir", "--import-inbox", "--import-inbox", "--enable-logging"],
      handoff,
    ),
  ).toEqual(["--user-data-dir", "--import-inbox", "--enable-logging"]);
});

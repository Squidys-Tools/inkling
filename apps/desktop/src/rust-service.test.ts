import { afterEach, beforeEach, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServiceChoice, rustProgram } from "./rust-service.ts";
import { writeServiceLaunch } from "./service/launch.ts";

let libraryDirectory: string;
beforeEach(() => {
  libraryDirectory = mkdtempSync(join(tmpdir(), "inkling-choice-"));
});
afterEach(() => rmSync(libraryDirectory, { recursive: true, force: true }));

const saved = () => readFileSync(join(libraryDirectory, "service.json"), "utf8").trim();

test("the Rust service runs only once it is chosen, and stays chosen", async () => {
  const ran: (string | null)[] = [];
  const open = () =>
    createServiceChoice({
      libraryDirectory,
      executable: "/inkling-library",
      restart: async () => void ran.push(choice.executable()),
    });
  let choice = open();
  expect(choice.executable()).toBeNull();
  expect(await choice.set(true)).toEqual({ available: true, enabled: true });
  choice = open();
  expect(choice.executable()).toBe("/inkling-library");
  await Promise.all([choice.set(false), choice.set(false), choice.set(true)]);
  expect(ran).toEqual(["/inkling-library", null, "/inkling-library"]);
});

test("a copy of inkling without the Rust service keeps the other one, whatever was chosen", async () => {
  for (const contents of ['{"rust":true}', "null", "{"]) {
    writeFileSync(join(libraryDirectory, "service.json"), contents);
    const choice = createServiceChoice({
      libraryDirectory,
      executable: null,
      restart: () => Promise.reject(new Error("nothing to restart")),
    });
    expect(choice.executable()).toBeNull();
    expect(await choice.set(true)).toEqual({ available: false, enabled: false });
  }
});

test("a Rust service that cannot run is given up, for the next launch too", async () => {
  const choice = createServiceChoice({
    libraryDirectory,
    executable: "/inkling-library",
    restart: () => {
      choice.giveUp();
      return Promise.reject(new Error("it kept stopping"));
    },
  });
  expect(await choice.set(true)).toEqual({ available: true, enabled: false });
  expect(saved()).toBe('{"rust":false}');
});

test("what the service opens itself is outside the archive only Electron can read", () => {
  const { args } = rustProgram({
    executable: "/inkling-library",
    libraryDirectory,
    build: "1",
    appVersion: "1",
    bundleDirectory: "/opt/inkling/resources/app.asar/dist/desktop",
    picturesDirectory: "/pictures",
    appCommand: ["/opt/inkling/inkling"],
    resourcesDirectory: "/opt/inkling/resources",
    appImage: undefined,
  });
  const given = (flag: string) => args[args.indexOf(flag) + 1]!.replaceAll("\\", "/");
  const unpacked = "/opt/inkling/resources/app.asar.unpacked/dist";
  expect(given("--renderer-directory")).toBe(`${unpacked}/renderer`);
  expect(given("--model-runtime")).toStartWith(
    "/opt/inkling/resources/app.asar.unpacked/node_modules/onnxruntime-node/bin/",
  );
});

test("an AppImage runs the service from the files of its own mount", () => {
  const { executable, args } = rustProgram({
    executable: "/tmp/.mount_first/resources/library-service/inkling-library",
    libraryDirectory,
    build: "1",
    appVersion: "1",
    bundleDirectory: "/tmp/.mount_first/resources/app.asar/dist/desktop",
    picturesDirectory: "/pictures",
    appCommand: ["/home/me/inkling.AppImage"],
    resourcesDirectory: "/tmp/.mount_first/resources",
    appImage: "/home/me/inkling.AppImage",
  });
  expect(executable).toBe("/home/me/inkling.AppImage");
  expect(args[1]).toContain("app.asar/dist/desktop/app-image.mjs");
  expect(args.filter((argument) => argument.includes(".mount_first"))).toEqual([]);
  expect(args[args.indexOf("--bundled-model-directory") + 1]?.replaceAll("\\", "/")).toBe(
    "{resources}/models",
  );
});

test("a service writing how to start it leaves the choice of service alone", async () => {
  writeFileSync(join(libraryDirectory, "service.json"), '{"rust":true}');
  await writeServiceLaunch(libraryDirectory, {
    appExecutable: "/inkling",
    appArguments: [],
    picturesDirectory: "/pictures",
    packaged: true,
  });
  expect(saved()).toBe('{"rust":true}');
});

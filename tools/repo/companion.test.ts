import { expect, test } from "bun:test";
import { companionBinaryName, companionCheckCommand, companionTarget } from "./companion.ts";

test("companion targets cover the packaged desktop platforms", () => {
  expect(companionTarget("win32", "x64")).toBe("x86_64-pc-windows-gnu");
  expect(companionTarget("win32", "x64", "library")).toBe("x86_64-pc-windows-msvc");
  expect(companionTarget("linux", "x64")).toBe("x86_64-unknown-linux-gnu");
  expect(companionTarget("darwin", "arm64")).toBe("aarch64-apple-darwin");
  expect(companionTarget("darwin", "x64")).toBe("x86_64-apple-darwin");
  expect(() => companionTarget("linux", "arm64")).toThrow();
});

test("companion binaries use the platform executable name", () => {
  expect(companionBinaryName("win32")).toBe("inkling-companion.exe");
  expect(companionBinaryName("linux")).toBe("inkling-companion");
  expect(companionBinaryName("darwin")).toBe("inkling-companion");
});

test("Rust checks use the explicit stable host toolchain, locked dependencies, and artifact target", () => {
  for (const command of ["clippy", "test"] as const) {
    const args = companionCheckCommand(command, "win32", "x64");
    expect(args.slice(0, 2)).toEqual(["cargo", "+stable-x86_64-pc-windows-gnu"]);
    expect(args).toContain("--locked");
    expect(args).toContain("--target");
    expect(args).toContain("x86_64-pc-windows-gnu");
    expect(args.join(" ").replaceAll("\\", "/")).toContain(".artifacts/companion-target");
  }
  expect(companionCheckCommand("clippy", "win32", "x64")).toContain("--all-targets");
  expect(companionCheckCommand("clippy", "win32", "x64").slice(-2)).toEqual(["-D", "warnings"]);
  expect(companionCheckCommand("fmt", "win32", "x64")).toContain("--check");
});

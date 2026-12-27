import { closeSync, openSync, readdirSync, readFileSync, readlinkSync } from "node:fs";
import { join } from "node:path";

// Runs the Rust library service from an AppImage, in the mount of a run of its own (`rustProgram`
// in ../rust-service.ts). The service takes this process's place, so no Node.js stays behind it.

const resources = process.resourcesPath;

const isRead = (descriptor: number) => {
  const flags = readFileSync(`/proc/self/fdinfo/${descriptor}`, "utf8");
  return (parseInt(/^flags:\s*(\d+)/m.exec(flags)?.[1] ?? "1", 8) & 3) === 0;
};

const pipes = readdirSync("/proc/self/fd").flatMap((name) => {
  const descriptor = Number(name);
  try {
    const target = readlinkSync(`/proc/self/fd/${name}`);
    return descriptor > 2 && target.startsWith("pipe:") ? [{ descriptor, target }] : [];
  } catch {
    // The one that listed the folder is closed again.
    return [];
  }
});

// This mount is there for as long as someone holds the pipe that its launcher left open, which is
// the one this process only reads: it holds both ends of its own.
const held = pipes.find(
  ({ descriptor, target }) =>
    isRead(descriptor) && pipes.filter((pipe) => pipe.target === target).length === 1,
);
if (held) {
  // Only the first three outlive `execve`, and the lowest free number is the one opened next.
  closeSync(0);
  openSync(`/proc/self/fd/${held.descriptor}`, "r");
}

const service = join(resources, "library-service/inkling-library");
const given = process.argv.slice(2).map((argument) => argument.replace("{resources}", resources));
process.execve!(service, [service, ...given]);

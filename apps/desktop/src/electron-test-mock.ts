import { EventEmitter } from "node:events";

export class FakeElectronUtilityProcess extends EventEmitter {
  sent: unknown[] = [];
  postMessage(message: unknown) {
    this.sent.push(message);
  }
  kill() {}
}

export const forkedElectronProcesses: FakeElectronUtilityProcess[] = [];

// Bun keeps one mocked CJS module instance across test files, so every electron mock in
// this suite must have the same shape; a partial mock leaks into the next file.
export const electronMock = {
  app: {
    getVersion: () => "0.1.0",
    isPackaged: true,
    relaunch: () => {},
    quit: () => {},
  },
  shell: { openPath: () => Promise.resolve("") },
  utilityProcess: {
    fork: () => {
      const child = new FakeElectronUtilityProcess();
      forkedElectronProcesses.push(child);
      return child;
    },
  },
};

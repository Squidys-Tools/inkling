import { describe, expect, test } from "bun:test";
import type { UpdateState } from "inkling-library-core/desktop";
import { createUpdateStore, updateNavRow, updateView } from "./updateModel.ts";

const idle: UpdateState = {
  channel: "latest",
  automaticUpdates: false,
  currentVersion: "1.0.0",
  status: "idle",
  availableVersion: null,
  downloadedVersion: null,
  progress: null,
  message: null,
  errorContext: null,
  installFailureTarget: null,
};
const available: UpdateState = { ...idle, status: "available", availableVersion: "1.1.0" };
const downloaded: UpdateState = { ...available, status: "downloaded", downloadedVersion: "1.1.0" };

function fakeBridge(initial: UpdateState) {
  const calls: string[] = [];
  let push: (state: UpdateState) => void = () => {};
  type Settle = { resolve: (state: UpdateState) => void; reject: (error: Error) => void };
  const settles = new Map<string, Settle>();
  let last = "";
  const call = (name: string) => () => {
    calls.push(name);
    last = name;
    return new Promise<UpdateState>((resolve, reject) => {
      settles.set(name, { resolve, reject });
    });
  };
  const bridge = {
    state: () => Promise.resolve(initial),
    check: call("check"),
    download: call("download"),
    install: call("install"),
    cancel: call("cancel"),
    setChannel: call("channel"),
    setAutomaticUpdates: call("automatic"),
    onState: (listener: (state: UpdateState) => void) => {
      push = listener;
      return () => {};
    },
  };
  return {
    bridge,
    calls,
    push: (state: UpdateState) => push(state),
    settle: (name = last) => settles.get(name)!,
  };
}

async function started(initial: UpdateState) {
  const fake = fakeBridge(initial);
  const store = createUpdateStore(fake.bridge);
  store.subscribe(() => {});
  await Promise.resolve();
  return { ...fake, store };
}

describe("update store", () => {
  test("runs one action at a time", async () => {
    const { store, calls, settle } = await started(available);
    const check = store.check();
    void store.download();
    void store.setChannel("nightly");
    expect(calls).toEqual(["check"]);
    expect(updateView(store.get())).toMatchObject({ pending: "check", isBusy: true });

    settle().resolve(available);
    await check;
    void store.download();
    expect(calls).toEqual(["check", "download"]);
  });

  test("saves the automatic-updates preference as one settings action", async () => {
    const { store, calls, settle } = await started(idle);
    const saving = store.setAutomaticUpdates(true);
    void store.check();
    expect(calls).toEqual(["automatic"]);
    expect(updateView(store.get())).toMatchObject({ pending: "automatic", isBusy: true });

    settle().resolve({ ...idle, automaticUpdates: true });
    await saving;
    expect(updateView(store.get())).toMatchObject({
      pending: null,
      state: { automaticUpdates: true },
    });
  });

  test("installs only a downloaded update, and offers the install again after it fails", async () => {
    const { store, calls, push, settle } = await started(available);
    await store.install("1.1.0");
    expect(calls).toEqual([]);

    push(downloaded);
    const install = store.install("1.1.0");
    settle().reject(new Error("authorization refused"));
    await install;

    const view = updateView(store.get());
    expect(view).toMatchObject({ isReadyToInstall: true, failedAction: "install" });
    expect(view.state?.message).toBe("authorization refused");
    expect(updateNavRow(view)?.action).toBe("install");
  });

  test("a failed download offers a retry, and a failed check or channel change a new check", async () => {
    const { store, settle } = await started(available);
    const download = store.download();
    settle().reject(new Error("offline"));
    await download;
    expect(updateNavRow(updateView(store.get()))).toMatchObject({
      label: "Download failed",
      action: "download",
    });

    const check = store.check();
    settle().reject(new Error("offline"));
    await check;
    expect(updateNavRow(updateView(store.get()))).toMatchObject({
      label: "Check failed",
      action: "check",
    });

    const channel = store.setChannel("nightly");
    settle().reject(new Error("preferences are read-only"));
    await channel;
    expect(updateNavRow(updateView(store.get()))?.action).toBe("check");
  });

  test("a failure main reports is read from its context, not from this window's last action", async () => {
    const { store, push } = await started(available);
    push({ ...available, status: "error", errorContext: "download", message: "disk full" });
    expect(updateNavRow(updateView(store.get()))).toMatchObject({
      label: "Download failed",
      action: "download",
    });
    push({ ...downloaded, status: "error", errorContext: "install", availableVersion: null });
    expect(updateNavRow(updateView(store.get()))).toMatchObject({
      label: "Install failed",
      action: "install",
    });
  });

  test("a retried download starts with its freshness check", async () => {
    const { store } = await started({ ...available, installFailureTarget: "1.1.0" });
    void store.download();
    expect(updateNavRow(updateView(store.get()))).toMatchObject({
      label: "Checking retry…",
      cancellable: true,
    });
  });

  test("cancels a download while it is the pending action", async () => {
    const { store, calls, settle } = await started(available);
    const download = store.download();
    const cancel = store.cancel();
    expect(calls).toEqual(["download", "cancel"]);
    expect(updateView(store.get())).toMatchObject({ pending: "download", cancelling: true });

    settle("cancel").resolve({ ...available, status: "downloading", progress: 12 });
    await cancel;
    settle("download").resolve({ ...available, status: "cancelled" });
    await download;
    expect(updateView(store.get())).toMatchObject({
      pending: null,
      cancelling: false,
      canDownload: true,
      state: { status: "cancelled" },
    });
  });

  test("the preview shows updates as disabled and never offers one", () => {
    const store = createUpdateStore(undefined);
    const view = updateView(store.get());
    expect(view.state?.status).toBe("disabled");
    expect(updateNavRow(view)).toBeNull();
  });
});

test.each([
  [{ status: "available" }, { label: "Update available", detail: "1.1.0", progress: null }],
  [
    { status: "downloading", progress: 42.4 },
    { label: "Downloading", detail: "42%", progress: 42.4 },
  ],
  [
    { status: "downloading", progress: null },
    { label: "Downloading", detail: null, progress: null },
  ],
  // Main reports 100% while it still checks the file's SHA512, so that is verifying, not done.
  [
    { status: "downloading", progress: 99.7 },
    { label: "Verifying download", detail: null, progress: 99.7 },
  ],
  [
    { status: "downloaded", downloadedVersion: "1.1.0" },
    { label: "Restart to update", detail: "1.1.0", progress: null },
  ],
  [{ status: "installing" }, { label: "Installing…", detail: null, progress: null }],
  [{ status: "disabled" }, null],
  [{ status: "up-to-date", availableVersion: null }, null],
] as const)("the sidebar row for %o reads %p", (change, expected) => {
  const view = updateView({
    state: { ...available, ...change },
    pending: null,
    cancelling: false,
  });
  const row = updateNavRow(view);
  expect(
    row === null ? null : { label: row.label, detail: row.detail, progress: row.progress },
  ).toEqual(expected);
});

test("the sidebar row says a downloaded automatic update installs when inkling quits", () => {
  const view = updateView({
    state: { ...downloaded, automaticUpdates: true },
    pending: null,
    cancelling: false,
  });
  expect(updateNavRow(view)?.description).toContain("installs when inkling quits");
});

test("automatic recovery carries the failed install through checking, downloading and ready rows", () => {
  const recovery = {
    ...available,
    automaticUpdates: true,
    installFailureTarget: "1.1.0",
  };
  const rows = [
    { state: { ...recovery, status: "checking" as const }, label: "Checking retry…" },
    {
      state: { ...recovery, status: "downloading" as const, progress: 42 },
      label: "Downloading retry",
    },
    {
      state: { ...recovery, status: "downloading" as const, progress: 99.7 },
      label: "Verifying retry",
    },
    {
      state: { ...recovery, status: "downloaded" as const, downloadedVersion: "1.1.0" },
      label: "Restart to retry",
    },
  ];
  for (const { state, label } of rows) {
    const row = updateNavRow(updateView({ state, pending: null, cancelling: false }));
    expect(row?.label).toBe(label);
    expect(row?.description).toContain("The previous installation of inkling 1.1.0 did not apply.");
  }
});

test("automatic recovery rows move forward without returning to the failure row", () => {
  const recovery = {
    ...available,
    automaticUpdates: true,
    installFailureTarget: "1.1.0",
  };
  const sequence: UpdateState[] = [
    recovery,
    { ...recovery, status: "checking" },
    { ...recovery, status: "downloading", progress: 0 },
    { ...recovery, status: "downloading", progress: 42 },
    { ...recovery, status: "downloading", progress: 99.7 },
    { ...recovery, status: "downloaded", downloadedVersion: "1.1.0" },
  ];
  const labels = sequence.map(
    (state) => updateNavRow(updateView({ state, pending: null, cancelling: false }))?.label,
  );
  expect(labels).toEqual([
    "Install failed",
    "Checking retry…",
    "Downloading retry",
    "Downloading retry",
    "Verifying retry",
    "Restart to retry",
  ]);
});

test("failed-install context persists through canceled and failed recovery rows", () => {
  const recovery = {
    ...available,
    automaticUpdates: true,
    installFailureTarget: "1.1.0",
  };
  const context = "The previous installation of inkling 1.1.0 did not apply.";
  const rows = [
    {
      state: {
        ...recovery,
        status: "cancelled" as const,
        message: "Download canceled. Nothing was installed.",
      },
      description: `${context} The retry download was canceled.`,
    },
    {
      state: {
        ...recovery,
        status: "error" as const,
        errorContext: "download" as const,
        message:
          "The update could not be downloaded or verified. Nothing was installed; try again.",
      },
      description: `${context} The retry could not be downloaded or verified.`,
    },
    {
      state: {
        ...recovery,
        status: "error" as const,
        errorContext: "check" as const,
        message:
          "Could not check this release channel. Check your connection or try again later; the publisher may not have released this channel yet.",
      },
      description: `${context} The retry check could not finish.`,
    },
  ];
  for (const { state, description } of rows) {
    const row = updateNavRow(updateView({ state, pending: null, cancelling: false }));
    expect(row).toMatchObject({ label: "Install failed", action: "download", description });
  }
});

test("a failed restart retry keeps the failed-install context and install retry affordance", () => {
  const row = updateNavRow(
    updateView({
      state: {
        ...downloaded,
        automaticUpdates: true,
        installFailureTarget: "1.1.0",
        status: "error",
        errorContext: "install",
        message:
          "Installation was canceled or failed. Nothing is reported as installed; retry or use the release installer.",
      },
      pending: null,
      cancelling: false,
    }),
  );
  expect(row).toMatchObject({ label: "Install failed", action: "install" });
  expect(row?.description).toBe(
    "The previous installation of inkling 1.1.0 did not apply. The restart retry was canceled or failed.",
  );
});

test("recovery copy names the changed target that reached the installer", () => {
  const row = updateNavRow(
    updateView({
      state: {
        ...downloaded,
        availableVersion: "1.2.0",
        downloadedVersion: "1.2.0",
        automaticUpdates: true,
        installFailureTarget: "1.2.0",
        status: "error",
        errorContext: "install",
        message:
          "Installation was canceled or failed. Nothing is reported as installed; retry or use the release installer.",
      },
      pending: null,
      cancelling: false,
    }),
  );
  expect(row).toMatchObject({ label: "Install failed", action: "install" });
  expect(row?.description).toBe(
    "The previous installation of inkling 1.2.0 did not apply. The restart retry was canceled or failed.",
  );
  expect(row?.description).not.toContain("1.1.0");
});

test("recovery copy keeps the prior target when a new download fails before the handoff", () => {
  const row = updateNavRow(
    updateView({
      state: {
        ...downloaded,
        availableVersion: "1.2.0",
        downloadedVersion: "1.2.0",
        automaticUpdates: true,
        installFailureTarget: "1.1.0",
        status: "error",
        errorContext: "install",
        message:
          "Installation was canceled or failed. Nothing is reported as installed; retry or use the release installer.",
      },
      pending: null,
      cancelling: false,
    }),
  );
  expect(row?.description).toBe(
    "The previous installation of inkling 1.1.0 did not apply. The restart retry was canceled or failed.",
  );
  expect(row?.description).not.toContain("1.2.0");
});

test("a failed quit install stays visible as a download retry until a recovery download is ready", () => {
  const failed = updateView({
    state: { ...available, installFailureTarget: "1.1.0" },
    pending: null,
    cancelling: false,
  });
  expect(updateNavRow(failed)).toMatchObject({
    label: "Install failed",
    action: "download",
  });
  expect(updateNavRow(failed)?.description).toContain("1.1.0");

  const recovered = updateView({
    state: { ...downloaded, installFailureTarget: "1.1.0" },
    pending: null,
    cancelling: false,
  });
  expect(updateNavRow(recovered)).toMatchObject({ label: "Restart to retry", action: "install" });
});

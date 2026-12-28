import type { ContextMenuItem } from "inkling-library-core/desktop";
import type { useNavigate } from "@tanstack/react-router";
import { desktop } from "../desktop.ts";
import { prepareItemOpen } from "../item/itemFlight.ts";
import { hostname, sanitizeExternalHref } from "../library/assets.ts";
import { type CardView, toCardView } from "../library/cardModel.ts";
import { libraryClient } from "../library/connection.ts";
import { cardById, cardFor, loadScope, shownScope } from "../library/cards.ts";
import { retryJob } from "../library/jobs.ts";
import { errorMessage } from "../library/errors.ts";
import { setInSpace, spacesStore } from "../library/spaces.ts";
import { showWrittenCard, showWrittenCards } from "../library/writes.ts";
import { showContextMenu } from "../menu/contextMenu.tsx";
import { confirm } from "../shell/confirm.ts";
import { dismissActionError, reportActionError } from "./actionError.ts";
import { itemSubject, notify } from "../notifications/toasts.ts";

type Navigate = ReturnType<typeof useNavigate>;

export function retryProcessing(jobId: string) {
  retryJob(jobId).then(
    (retried) => {
      if (!retried) reportActionError("That processing job is no longer available to retry.");
    },
    (error: unknown) => reportActionError(`Couldn’t try again: ${errorMessage(error)}`),
  );
}

export function openItem(view: CardView, navigate: Navigate) {
  const from = location.href;
  void prepareItemOpen(view.id).then((current) => {
    // The card may scroll into view first: a route change in that time cancels the open.
    if (current && location.href === from)
      void navigate({ to: "/item/$id", params: { id: view.id } });
  });
}

export function openReader(view: CardView, navigate: Navigate) {
  void navigate({ to: "/item/$id/read", params: { id: view.id } });
}

async function run(failure: string, action: () => Promise<unknown>) {
  try {
    await action();
    dismissActionError();
    return true;
  } catch (error) {
    reportActionError(`${failure}: ${errorMessage(error)}`);
    return false;
  }
}

/** Moves an item to the Trash (the library's `archived` flag) or back, with Undo in the toast. */
export const setArchived = (id: string, archived: boolean) =>
  run(archived ? "Couldn’t move this to the Trash" : "Couldn’t restore this", async () => {
    const written = await (await libraryClient()).setArchived({ id, archived });
    showWrittenCard(written);
    const view = toCardView(written);
    notify(archived ? "Moved to Trash" : "Restored to library", {
      id: `archive:${id}`,
      description: view.title,
      subject: itemSubject(view),
      action: {
        label: "Undo",
        run: async () => {
          showWrittenCard(await (await libraryClient()).setArchived({ id, archived: !archived }));
        },
      },
    });
  });

const counted = (count: number) => `${count.toLocaleString()} ${count === 1 ? "item" : "items"}`;

/** Archives or restores many items at once, with one Undo that moves back all it moved. */
export const setManyArchived = (ids: readonly string[], archived: boolean) =>
  run(archived ? "Couldn’t move these to the Trash" : "Couldn’t restore these", async () => {
    const client = await libraryClient();
    const moved = await client.setArchivedMany({ ids, archived });
    const [first] = moved;
    if (!first) return;
    showWrittenCards(moved);
    const view = toCardView(first);
    notify(
      archived
        ? `Moved ${counted(moved.length)} to the Trash`
        : `Restored ${counted(moved.length)}`,
      {
        id: `archive-many:${first.id}`,
        description:
          moved.length === 1 ? view.title : `“${view.title}” and ${moved.length - 1} more`,
        subject: itemSubject(view),
        action: {
          label: "Undo",
          run: async () => {
            const back = moved.map((card) => card.id);
            showWrittenCards(await client.setArchivedMany({ ids: back, archived: !archived }));
          },
        },
      },
    );
  });

/** Files many items in a Space or takes them out, with one Undo that reverses what it changed. */
export const setManyInSpace = (spaceId: string, ids: readonly string[], filed: boolean) =>
  run(
    filed ? "Couldn’t add these to the Pile" : "Couldn’t take these out of the Pile",
    async () => {
      const client = await libraryClient();
      const change = async (itemIds: readonly string[], into: boolean) => {
        const changed = into
          ? await client.addManyToSpace({ spaceId, itemIds })
          : await client.removeManyFromSpace({ spaceId, itemIds });
        const shown = shownScope.get();
        if (shown._tag === "Space" && shown.spaceId === spaceId) void loadScope(shown);
        return changed;
      };
      const changed = await change(ids, filed);
      const space = spacesStore.get().spaces.find((candidate) => candidate.id === spaceId);
      const name = space?.name ?? "the Pile";
      const title =
        changed.length === 0
          ? filed
            ? `Already in ${name}`
            : `Not in ${name}`
          : filed
            ? `Added ${counted(changed.length)} to ${name}`
            : `Removed ${counted(changed.length)} from ${name}`;
      notify(title, {
        id: `space-many:${spaceId}`,
        subject: space && { _tag: "Space", space },
        action:
          changed.length > 0 ? { label: "Undo", run: () => change(changed, !filed) } : undefined,
      });
    },
  );

/** Copies the web links of these items, one per line, in the order given. */
export function copyLinks(ids: readonly string[]) {
  const urls = linksOf(ids);
  if (urls.length === 0) return;
  navigator.clipboard.writeText(urls.join("\n")).then(
    () =>
      notify(urls.length === 1 ? "Link copied" : `${urls.length.toLocaleString()} links copied`, {
        id: "copy-link",
      }),
    () => reportActionError("Couldn’t copy the links."),
  );
}

export function openSafeExternalUrl(rawUrl: string | null | undefined) {
  const safeUrl = sanitizeExternalHref(rawUrl);
  if (!safeUrl) return false;
  if (desktop) void desktop.openExternal(safeUrl);
  else window.open(safeUrl, "_blank", "noopener,noreferrer");
  return true;
}

export const linksOf = (ids: readonly string[]) =>
  ids.flatMap((id) => {
    const card = cardFor(id);
    const url = card ? sanitizeExternalHref(toCardView(card).webUrl) : undefined;
    return url ? [url] : [];
  });

/** Delete or Backspace on a card moves it to the Trash; false when no card in the library has focus. */
export function trashFocusedCard() {
  const focused = document.activeElement;
  const id = focused instanceof HTMLElement ? focused.dataset.itemId : undefined;
  if (!id || cardById(id)?.archived !== false) return false;
  void setArchived(id, true);
  return true;
}

/** Deleting is the one action that cannot be undone, so the card menu and the item view ask first. */
export function confirmDeleteForever(title: string) {
  return confirm({
    message: `Delete “${title}” for good?`,
    detail: "It leaves every Pile and Trail, and its files are removed from the library.",
    confirmLabel: "Delete",
    destructive: true,
  });
}

export async function deleteForever(view: CardView) {
  if (await confirmDeleteForever(view.title))
    await run("Couldn’t delete this", async () => {
      await (await libraryClient()).deleteItem({ id: view.id });
      notify("Deleted permanently", { description: view.title });
    });
}

export async function emptyTrash(count: number) {
  const confirmed = await confirm({
    message:
      count === 1
        ? "Delete the item in the Trash for good?"
        : `Delete all ${count.toLocaleString()} items in the Trash for good?`,
    detail: "They leave every Pile and Trail, and their files are removed from the library.",
    confirmLabel: "Empty Trash",
    destructive: true,
  });
  if (confirmed)
    await run("Couldn’t empty the Trash", async () => {
      const deleted = await (await libraryClient()).deleteArchived({});
      notify(
        deleted.length === 1
          ? "Deleted 1 item permanently"
          : `Deleted ${deleted.length.toLocaleString()} items permanently`,
      );
    });
}

export async function openCardMenu(
  view: CardView,
  at: { x: number; y: number },
  navigate: Navigate,
) {
  const scope = shownScope.get();
  const current =
    scope._tag === "Space" && spacesStore.get().spaces.find((s) => s.id === scope.spaceId);
  const changeSpace = async (spaceId: string, filed: boolean) => {
    if (await setInSpace(spaceId, view.id, filed)) {
      const shown = shownScope.get();
      if (shown._tag === "Space" && shown.spaceId === spaceId) void loadScope(shown);
    }
  };
  const items: ContextMenuItem[] = [];
  const actions = new Map<string, () => unknown>();
  const add = (id: string, label: string, action: () => unknown, destructive = false) => {
    items.push({ type: "item", id, label, destructive });
    actions.set(id, action);
  };
  const separate = () => {
    if (items.length > 0 && items.at(-1)?.type !== "separator") items.push({ type: "separator" });
  };

  if (view.archived) {
    add("restore", "Restore to library", () => setArchived(view.id, false));
    separate();
    add("delete", "Delete permanently", () => deleteForever(view), true);
  } else {
    add("open", "Open", () => openItem(view, navigate));
    if (view.hasArticleContent) add("read", "Read", () => openReader(view, navigate));
    const safeWebUrl = sanitizeExternalHref(view.webUrl);
    if (safeWebUrl) {
      const url = safeWebUrl;
      add("original", `Open ${hostname(url) ?? "original"}`, () => openSafeExternalUrl(url));
      add("copy", "Copy link", () =>
        navigator.clipboard.writeText(url).then(
          () =>
            notify("Link copied", {
              id: "copy-link",
              description: hostname(url) ?? url,
              subject: itemSubject(view),
            }),
          () => reportActionError("Couldn’t copy the link."),
        ),
      );
    }
    if (desktop) {
      const bridge = desktop;
      if (view.kind === "Image")
        add("copy-image", "Copy image", () =>
          run("Couldn’t copy the image", async () => {
            const { scaled } = await bridge.copyItemImage(view.id);
            notify(scaled ? "Image copied at a smaller size" : "Image copied", {
              id: "copy-image",
              description: view.title,
              subject: itemSubject(view),
            });
          }),
        );
      if (view.hasLocalFile)
        add("folder", "Show in folder", () =>
          run("Couldn’t show this file", () => bridge.showItemInFolder(view.id)),
        );
    }
    if (current) {
      separate();
      add("remove-here", `Remove from ${current.name}`, () => changeSpace(current.id, false));
    }
    const regular = spacesStore.get().spaces.filter((space) => space.kind === "regular");
    if (spacesStore.get().spaces.length > 0) {
      let filed: Set<string>, excluded: Set<string>;
      try {
        const client = await libraryClient();
        const sets = await Promise.all([
          client.itemSpaces({ itemId: view.id }),
          client.itemSpaceExclusions({ itemId: view.id }),
        ]);
        filed = new Set(sets[0]);
        excluded = new Set(sets[1]);
      } catch {
        reportActionError("Couldn’t load this item’s Pile and Trail options.");
        return;
      }
      for (const space of spacesStore
        .get()
        .spaces.filter((s) => s.kind === "smart" && excluded.has(s.id)))
        add(`allow:${space.id}`, `Add to ${space.name}`, () => changeSpace(space.id, true));
      separate();
      for (const space of regular) {
        const isFiled = filed.has(space.id);
        add(
          `space:${space.id}`,
          isFiled ? `Remove from ${space.name}` : `Add to ${space.name}`,
          () => changeSpace(space.id, !isFiled),
        );
      }
    }
    separate();
    add("archive", "Move to Trash", () => setArchived(view.id, true));
  }

  const chosen = await showContextMenu(items, at);
  const action = chosen ? actions.get(chosen) : undefined;
  if (action) await action();
}

import type { CapturedItem, ItemDetail, LibraryChange } from "@inkling/contracts";

export type CaptureOutcome =
  | (ItemDetail & { readonly _tag: "created" })
  | (ItemDetail & { readonly _tag: "restored" })
  | (ItemDetail & { readonly _tag: "existing" });

export const createdCapture = (item: ItemDetail): CaptureOutcome => ({ ...item, _tag: "created" });
export const restoredCapture = (item: ItemDetail): CaptureOutcome => ({
  ...item,
  _tag: "restored",
});
export const existingCapture = (item: ItemDetail): CaptureOutcome => ({
  ...item,
  _tag: "existing",
});

export function captureOutcomeChanges(outcome: CaptureOutcome): ReadonlyArray<LibraryChange> {
  switch (outcome._tag) {
    case "created":
      return [{ _tag: "ItemsChanged", ids: [outcome.id] }];
    case "restored":
      return [{ _tag: "ItemsChanged", ids: [outcome.id] }, { _tag: "SpacesChanged" }];
    case "existing":
      return [];
    default: {
      const exhaustive: never = outcome;
      return exhaustive;
    }
  }
}

// `existing` stays on the wire for capture clients; the outcome tag itself does not.
export function capturedItem(outcome: CaptureOutcome): CapturedItem {
  const { _tag, ...item } = outcome;
  return { ...item, existing: outcome._tag !== "created" };
}

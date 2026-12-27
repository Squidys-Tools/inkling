import type { CapturedItem } from "inkling-library-core";
import { showNewCards } from "../library/cards.ts";
import { cardFromDetail } from "../library/cardModel.ts";
import { libraryClient, type LibraryClient } from "../library/connection.ts";
import { errorMessage } from "../library/errors.ts";
import { refreshJobs } from "../library/jobs.ts";
import { libraryQuery, reread } from "../queryClient.ts";
import { notify, notifyError } from "../notifications/toasts.ts";
import aurora from "./samples/aurora.jpg";
import cloudWatching from "./samples/cloud-watching.pdf";
import earthrise from "./samples/earthrise.jpg";
import greatWave from "./samples/great-wave.jpg";
import trainBooking from "./samples/train-booking.png";
import wheatField from "./samples/wheat-field.jpg";

/** What the samples banner suggests searching for; each finds a sample in the preview too. */
export const sampleSearches = ["wave", "Kyoto"];

const file = (url: string, fileName: string, mimeType: string) => async (client: LibraryClient) =>
  client.saveFile({
    fileName,
    mimeType,
    bytes: new Uint8Array(await (await fetch(url)).arrayBuffer()),
    sample: true,
  });

// Bundled with the app, so adding them needs no network. Credits are in samples/README.md.
// Listed as the grid shows them, newest first.
const samples: ((client: LibraryClient) => Promise<CapturedItem>)[] = [
  file(greatWave, "The Great Wave off Kanagawa, Hokusai.jpg", "image/jpeg"),
  (client) =>
    client.createNote({
      body: [
        "# Garden plans for spring",
        "",
        "- Move the rosemary to the sunny corner by the fence",
        "- Sow sweet peas against the trellis in March",
        "- Two cherry tomatoes and one beefsteak",
        "- Ask next door how they keep their hydrangea blue",
        "",
        "Water early in the morning, not at night.",
      ].join("\n"),
      metadata: { captureSource: "sample" },
      sample: true,
    }),
  file(earthrise, "Earthrise, Apollo 8, 1968.jpg", "image/jpeg"),
  (client) =>
    client.createQuote({
      body: "I went to the woods because I wished to live deliberately, to front only the essential facts of life, and see if I could not learn what it had to teach.",
      attribution: "Henry David Thoreau, Walden",
      metadata: { captureSource: "sample" },
      sample: true,
    }),
  file(trainBooking, "Train booking, Tokyo to Kyoto.png", "image/png"),
  file(wheatField, "Wheat Field with Cypresses, Van Gogh.jpg", "image/jpeg"),
  file(cloudWatching, "A few minutes of cloud watching.pdf", "application/pdf"),
  file(aurora, "Aurora over the Earth, from the ISS.jpg", "image/jpeg"),
];

export const sampleCountQuery = libraryQuery(
  ["sampleCount"],
  (client) => client.sampleCount({}),
  (change) => change._tag === "ItemsChanged" || change._tag === "ItemsRemoved",
);
const recount = () => reread({ queryKey: sampleCountQuery.queryKey });

/**
 * Saves the samples through the same calls capture makes, so the full app reads,
 * indexes and embeds them like anything else. Each card shows as soon as its save lands.
 */
export async function addSamples() {
  try {
    const client = await libraryClient();
    // Saved oldest first, so the grid shows them in the order listed.
    for (const save of samples.toReversed()) {
      const saved = await save(client);
      if (saved.existing) continue;
      showNewCards([cardFromDetail(saved)]);
      void refreshJobs([saved.id]);
    }
  } catch (error) {
    notifyError("Couldn’t add the samples", errorMessage(error), "samples");
  } finally {
    recount();
  }
}

/** Deletes every sample still in the library. Nothing the user saved is a sample. */
export async function removeSamples() {
  try {
    const removed = await (await libraryClient()).removeSamples({});
    notify(removed.length === 1 ? "Sample removed" : "Samples removed", { id: "samples" });
  } catch (error) {
    notifyError("Couldn’t remove the samples", errorMessage(error), "samples");
  } finally {
    recount();
  }
}

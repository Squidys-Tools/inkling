import { createFileRoute } from "@tanstack/react-router";
import { seo } from "../layout/seo.ts";
import { LegalDocument } from "../pages/LegalDocument.tsx";

export const Route = createFileRoute("/legal/copyright")({
  head: () =>
    seo({
      title: "Copyright & Takedown Policy · inkling",
      description:
        "How to submit copyright takedown notices and counter-notices for Inkling Cloud and shared Piles and Trails.",
      path: "/legal/copyright",
    }),
  component: Copyright,
});

function Copyright() {
  return <LegalDocument slug="copyright" />;
}

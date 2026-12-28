import { createFileRoute } from "@tanstack/react-router";
import { seo } from "../layout/seo.ts";
import { LegalDocument } from "../pages/LegalDocument.tsx";

export const Route = createFileRoute("/legal/trademarks")({
  head: () =>
    seo({
      title: "Brand & Fork Guidelines · inkling",
      description: "How to refer to inkling and rebrand public forks of the MIT-licensed codebase.",
      path: "/legal/trademarks",
    }),
  component: Trademarks,
});

function Trademarks() {
  return <LegalDocument slug="trademarks" />;
}

import { createFileRoute } from "@tanstack/react-router";
import { seo } from "../layout/seo.ts";
import { LegalDocument } from "../pages/LegalDocument.tsx";

export const Route = createFileRoute("/legal/acceptable-use")({
  head: () =>
    seo({
      title: "Acceptable Use Policy · inkling",
      description: "Rules for Inkling Cloud, hosted web apps, and shared Pile and Trail links.",
      path: "/legal/acceptable-use",
    }),
  component: AcceptableUse,
});

function AcceptableUse() {
  return <LegalDocument slug="acceptable-use" />;
}

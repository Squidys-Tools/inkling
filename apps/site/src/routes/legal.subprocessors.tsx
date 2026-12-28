import { createFileRoute } from "@tanstack/react-router";
import { seo } from "../layout/seo.ts";
import { LegalDocument, legalDocument } from "../pages/LegalDocument.tsx";

const entry = legalDocument("subprocessors");

export const Route = createFileRoute("/legal/subprocessors")({
  head: () =>
    seo({ title: `${entry.label} · inkling`, description: entry.summary, path: entry.path }),
  component: () => <LegalDocument slug="subprocessors" />,
});

import { createFileRoute } from "@tanstack/react-router";
import { seo } from "../layout/seo.ts";
import { LegalDocument } from "../pages/LegalDocument.tsx";
import { legalDocument } from "../pages/legalDocuments.ts";
import { Wire } from "../pages/Wire.tsx";

const entry = legalDocument("privacy");

export const Route = createFileRoute("/legal/privacy")({
  head: () =>
    seo({ title: `${entry.label} · inkling`, description: entry.summary, path: entry.path }),
  // Under the policy, on a hairline of its own: section 2 of it, in motion.
  component: () => <LegalDocument slug="privacy" after={<Wire />} />,
});

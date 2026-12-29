import { createFileRoute } from "@tanstack/react-router";
import { seo } from "../layout/seo.ts";
import { LegalDocument } from "../pages/LegalDocument.tsx";

export const Route = createFileRoute("/legal/refunds")({
  head: () =>
    seo({
      title: "Billing, Cancellation & Refunds · inkling",
      description:
        "Invite-only beta terms, Beta Founder lock-in rules, cancellations, and 14-day refunds for Inkling Cloud.",
      path: "/legal/refunds",
    }),
  component: Refunds,
});

function Refunds() {
  return <LegalDocument slug="refunds" />;
}

import acceptableUse from "../legal/acceptable-use.md?raw";
import cookies from "../legal/cookies.md?raw";
import copyright from "../legal/copyright.md?raw";
import openSource from "../legal/open-source.md?raw";
import privacy from "../legal/privacy.md?raw";
import refunds from "../legal/refunds.md?raw";
import subprocessors from "../legal/subprocessors.md?raw";
import terms from "../legal/terms.md?raw";
import trademarks from "../legal/trademarks.md?raw";

export type LegalSlug =
  | "privacy"
  | "terms"
  | "acceptable-use"
  | "copyright"
  | "refunds"
  | "cookies"
  | "subprocessors"
  | "open-source"
  | "trademarks";

export const legalDocuments: {
  slug: LegalSlug;
  path: `/legal/${LegalSlug}`;
  label: string;
  title: string;
  accent: string;
  summary: string;
  source: string;
}[] = [
  {
    slug: "privacy",
    path: "/legal/privacy",
    label: "Privacy Policy",
    title: "Privacy",
    accent: "policy.",
    summary:
      "What we collect through Inkling Cloud and this site, what we never collect from the app, and your rights.",
    source: privacy,
  },
  {
    slug: "terms",
    path: "/legal/terms",
    label: "Terms of Service",
    title: "Terms of",
    accent: "service.",
    summary:
      "The agreement for Inkling Cloud: the beta, encryption and your keys, shared links, fees and leaving.",
    source: terms,
  },
  {
    slug: "acceptable-use",
    path: "/legal/acceptable-use",
    label: "Acceptable Use",
    title: "Acceptable",
    accent: "use.",
    summary:
      "What is not allowed on Inkling Cloud or shared Pile and Trail links, and how abuse reports are handled.",
    source: acceptableUse,
  },
  {
    slug: "copyright",
    path: "/legal/copyright",
    label: "Copyright & Takedown",
    title: "Copyright &",
    accent: "takedowns.",
    summary:
      "How to submit DMCA or copyright takedown notices, counter-notices, and repeat-infringer rules.",
    source: copyright,
  },
  {
    slug: "refunds",
    path: "/legal/refunds",
    label: "Billing & Refunds",
    title: "Billing &",
    accent: "refunds.",
    summary:
      "Invite-only beta terms, Beta Founder lock-in rules, cancellations, and 14-day initial refunds.",
    source: refunds,
  },
  {
    slug: "cookies",
    path: "/legal/cookies",
    label: "Cookie Notice",
    title: "Cookies",
    accent: "& storage.",
    summary:
      "The cookies and browser storage each inkling property uses, and the ones we never use.",
    source: cookies,
  },
  {
    slug: "subprocessors",
    path: "/legal/subprocessors",
    label: "Subprocessors",
    // A soft hyphen, so the long word can break on a phone.
    title: "Sub­processors",
    accent: "notice.",
    summary:
      "Who helps run inkling, what each of them receives, and where your library is stored.",
    source: subprocessors,
  },
  {
    slug: "open-source",
    path: "/legal/open-source",
    label: "Open Source & Credits",
    title: "Open source",
    accent: "& credits.",
    summary:
      "The MIT License, what it covers, third-party components, trademarks, and the people behind our pictures.",
    source: openSource,
  },
  {
    slug: "trademarks",
    path: "/legal/trademarks",
    label: "Brand & Forks",
    title: "Brand &",
    accent: "forks.",
    summary:
      "What you can do freely with MIT forks, and how to name and icon modified builds cleanly.",
    source: trademarks,
  },
];

export function legalDocument(slug: LegalSlug) {
  return legalDocuments.find((entry) => entry.slug === slug)!;
}

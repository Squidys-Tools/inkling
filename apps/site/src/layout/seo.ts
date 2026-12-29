import dmSans from "@fontsource-variable/dm-sans/files/dm-sans-latin-wght-normal.woff2?url";
import ogMeadow from "../media/og-meadow.jpg?url&no-inline";

// Vercel names the production domain at build time. Without it, as in local
// builds, share links stay relative and no sitemap is written.
const origin = import.meta.env.VITE_SITE_URL;

/** The tags a page shares itself with: its title, its description and where it lives. */
export function seo({
  title,
  description,
  path,
}: {
  title: string;
  description: string;
  path: string;
}) {
  return {
    meta: [
      { title },
      { name: "description", content: description },
      { property: "og:title", content: title },
      { property: "og:description", content: description },
      ...(origin ? [{ property: "og:url", content: `${origin}${path}` }] : []),
    ],
    links: [
      ...(origin ? [{ rel: "canonical", href: `${origin}${path}` }] : []),
      // The landing overrides every display face with Red Hat, so only the app-shaped
      // marketing pages spend a connection on DM Sans before hydration.
      ...(path === "/"
        ? []
        : [
            {
              rel: "preload",
              href: dmSans,
              as: "font",
              type: "font/woff2",
              crossOrigin: "anonymous" as const,
            },
          ]),
    ],
  };
}

export const shareImage = `${origin}${ogMeadow}`;
export const shareImageAlt =
  "inkling: finally, you can just find it. Two pictures float above a meadow at sunset beside the ink blot mascot.";

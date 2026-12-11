import { createFileRoute } from "@tanstack/react-router";
import { LandingPage } from "../landing/LandingPage.tsx";
import { seo } from "../layout/seo.ts";
export const Route = createFileRoute("/")({
  head: () => {
    const tags = seo({
      title: "inkling — finally, you can just find it",
      description:
        "A private visual library for your desktop. Save articles, images, screenshots, PDFs, notes, quotes and video links, then find them again by describing them.",
      path: "/",
    });
    return {
      ...tags,
      links: [...tags.links, { rel: "preload", href: "/media/art/meadow.webp", as: "image" }],
    };
  },
  component: LandingPage,
});

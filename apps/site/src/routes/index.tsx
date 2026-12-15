import { createFileRoute } from "@tanstack/react-router";
import { LandingPage } from "../landing/LandingPage.tsx";
import { seo } from "../layout/seo.ts";
import { meadowSizes, portrait } from "../landing/Hero.tsx";
import { picture } from "../media.ts";

// The meadow is the first thing painted, so fetch it with the page, the same copy the hero's
// <picture> picks: the tall crop on a tall screen, the whole painting otherwise.
const meadowPreloads = [
  ["art/meadow-portrait", meadowSizes.portrait, portrait],
  ["art/meadow", meadowSizes.landscape, `not all and ${portrait}`],
].map(([name, sizes, media]) => {
  const { srcSet, sizes: imageSizes } = picture(name!, sizes!);
  return {
    rel: "preload",
    as: "image",
    imageSrcSet: srcSet,
    imageSizes,
    media,
    fetchPriority: "high" as const,
  };
});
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
      links: [...tags.links, ...meadowPreloads],
    };
  },
  component: LandingPage,
});

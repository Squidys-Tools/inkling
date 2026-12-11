import * as stylex from "@stylexjs/stylex";
import { color, font, paintColor, siteColor } from "@inkling/ui/tokens.stylex";
import {
  createRootRoute,
  HeadContent,
  Outlet,
  Scripts,
  useRouterState,
} from "@tanstack/react-router";
import { SiteFooter } from "../landing/SiteFooter.tsx";
import { PageChange } from "../landing/PageChange.tsx";
import { Header } from "../layout/Header.tsx";
import { NotFound } from "../layout/NotFound.tsx";
import { shareImage, shareImageAlt } from "../layout/seo.ts";
import { site, media } from "../landing/site.stylex.ts";
import { registerFonts } from "@inkling/ui";
import dmSans from "@fontsource-variable/dm-sans/files/dm-sans-latin-wght-normal.woff2?url";
import lora from "@fontsource/lora/files/lora-latin-500-italic.woff2?url";
import mono from "@fontsource/dm-mono/files/dm-mono-latin-400-normal.woff2?url";
import { type ReactNode, Suspense, useEffect } from "react";
const stylesheet = import.meta.env.DEV ? "/virtual:stylex.css" : "/assets/stylex.css";
export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1" },
      { title: "inkling" },
      { name: "theme-color", content: siteColor.browserChrome },
      { property: "og:type", content: "website" },
      { property: "og:site_name", content: "inkling" },
      { property: "og:image", content: shareImage },
      { property: "og:image:width", content: "1200" },
      { property: "og:image:height", content: "630" },
      { property: "og:image:alt", content: shareImageAlt },
      { name: "twitter:card", content: "summary_large_image" },
      { name: "twitter:image", content: shareImage },
      { name: "twitter:image:alt", content: shareImageAlt },
    ],
    styles: [
      {
        children: `@font-face{font-family:"DM Sans Variable";src:url(${dmSans}) format("woff2");font-weight:100 1000;font-display:swap}
@font-face{font-family:Epilogue;src:url(/media/epilogue.woff2) format("woff2");font-weight:100 900;font-display:swap}
@font-face{font-family:Lora;src:url(${lora}) format("woff2");font-weight:500;font-style:italic;font-display:swap}
@font-face{font-family:"DM Mono";src:url(${mono}) format("woff2");font-weight:400;font-display:swap}`,
      },
    ],
    links: [
      { rel: "stylesheet", href: stylesheet },
      { rel: "icon", href: "/media/inkling-mark.png" },
      { rel: "apple-touch-icon", href: "/icon.png" },
      {
        rel: "preload",
        href: "/media/epilogue.woff2",
        as: "font",
        type: "font/woff2",
        crossOrigin: "anonymous",
      },
      { rel: "preload", href: lora, as: "font", type: "font/woff2", crossOrigin: "anonymous" },
    ],
  }),
  shellComponent: Shell,
  component: Layout,
  notFoundComponent: () => (
    <Suspense>
      <NotFound />
    </Suspense>
  ),
});
function Layout() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const dark = path === "/waitlist" || path === "/credits";
  useEffect(() => {
    if (dark) registerFonts();
  }, [dark]);
  return (
    <>
      <a href="#main" {...stylex.props(styles.skip)}>
        Skip to content
      </a>
      <PageChange />
      <Header key={path} dark={dark} />
      <div data-footer-1="" data-theme="dark" {...stylex.props(styles.ground)}>
        <div data-footer-page="" {...stylex.props(styles.page, dark && styles.dark)}>
          <Outlet />
        </div>
        <SiteFooter />
      </div>
    </>
  );
}
function Shell({ children }: { children: ReactNode }) {
  return (
    <html lang="en" {...stylex.props(styles.html)}>
      <head>
        <HeadContent />
      </head>
      <body {...stylex.props(styles.body)}>
        {children}
        <Scripts />
      </body>
    </html>
  );
}
const styles = stylex.create({
  html: {
    colorScheme: "light",
    backgroundColor: paintColor.paper,
    color: paintColor.ink,
    fontFamily: site.sans,
    WebkitFontSmoothing: "antialiased",
    scrollPaddingTop: "24px",
    scrollBehavior: { default: "smooth", [media.reduced]: "auto" },
  },
  body: { margin: 0, overflowX: "clip" },
  ground: { backgroundColor: paintColor.night },
  page: {
    backgroundColor: paintColor.paper,
    position: "relative",
    zIndex: 2,
    overflow: "clip",
    transformOrigin: "50% 100%",
    willChange: "transform",
  },
  dark: {
    colorScheme: "dark",
    color: color.ink,
    backgroundColor: color.window,
    fontFamily: font.body,
    paddingTop: "76px",
    minHeight: "80svh",
  },
  skip: {
    position: "fixed",
    zIndex: 250,
    top: "12px",
    left: "20px",
    padding: "12px 20px",
    borderRadius: "999px",
    backgroundColor: paintColor.ink,
    color: paintColor.cream,
    fontWeight: 600,
    textDecoration: "none",
    transform: { default: "translateY(-150%)", ":focus": "none" },
    outline: { default: "none", ":focus-visible": `2px solid ${paintColor.peach}` },
    outlineOffset: "3px",
  },
});

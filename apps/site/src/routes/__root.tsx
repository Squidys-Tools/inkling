import * as stylex from "@stylexjs/stylex";
import { color, font } from "@inkling/ui/tokens.stylex";
import { paintColor, siteColor } from "../tokens.stylex.ts";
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
import { stylesFor } from "../allStyles.ts";
import dmSans from "@fontsource-variable/dm-sans/files/dm-sans-latin-wght-normal.woff2?url";
import lora from "@fontsource/lora/files/lora-latin-500-italic.woff2?url";
import mono from "@fontsource/dm-mono/files/dm-mono-latin-400-normal.woff2?url";
import epilogue from "../media/epilogue-latin.woff2?url";
import epilogueExtended from "../media/epilogue-ext.woff2?url";
import { type ReactNode, Suspense, useEffect } from "react";
// Epilogue is split in two so a page loads only the letters it uses: Latin with its accents, and
// the rarer letters, figures and symbols the face also draws.
const epilogueRange =
  "U+0000-017F,U+0192,U+0218-021B,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0300-0304,U+0308,U+030C,U+0327,U+0329,U+2000-206F,U+20AC,U+2122,U+2190-2199,U+2212,U+2215,U+FEFF,U+FFFD";
const epilogueExtendedRange =
  "U+018F,U+019D,U+01A0-01A1,U+01AF-01B0,U+01B7,U+01C4-01DC,U+01DE-01DF,U+01E4-01EB,U+01EE-01EF,U+01FA-0217,U+0228-022D,U+0230-0233,U+0237,U+0259,U+0272,U+0292,U+02C7,U+02C9,U+02D8-02D9,U+02DB,U+02DD,U+0306-0307,U+0309-030B,U+030F,U+0311-0312,U+031B,U+0323-0324,U+0326,U+0328,U+032E,U+0331,U+0335-0338,U+1E08-1E09,U+1E0C-1E0F,U+1E14-1E17,U+1E1C-1E1D,U+1E20-1E21,U+1E24-1E25,U+1E2A-1E2B,U+1E2E-1E2F,U+1E36-1E37,U+1E3A-1E3B,U+1E42-1E49,U+1E4C-1E53,U+1E5A-1E5B,U+1E5E-1E69,U+1E6C-1E6F,U+1E78-1E7B,U+1E80-1E85,U+1E8F,U+1E92-1E93,U+1E97,U+1E9E,U+1EA0-1EF9,U+2070,U+2074-2079,U+2080-2089,U+20A1,U+20A3-20A4,U+20A6-20A7,U+20A9,U+20AB,U+20AD,U+20B1-20B2,U+20B5,U+20B9-20BA,U+20BC-20BD,U+2116,U+215B-215E,U+2219,U+2248,U+2260,U+2264-2265,U+25CA,U+FB01-FB02";
const stylesheet = import.meta.env.DEV ? "/virtual:stylex.css" : "/assets/stylex.css";
export const Route = createRootRoute({
  beforeLoad: ({ location }) => stylesFor(location.pathname),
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
@font-face{font-family:Epilogue;src:url(${epilogue}) format("woff2");font-weight:100 900;font-display:swap;unicode-range:${epilogueRange}}
@font-face{font-family:Epilogue;src:url(${epilogueExtended}) format("woff2");font-weight:100 900;font-display:swap;unicode-range:${epilogueExtendedRange}}
@font-face{font-family:Lora;src:url(${lora}) format("woff2");font-weight:500;font-style:italic;font-display:swap}
@font-face{font-family:"DM Mono";src:url(${mono}) format("woff2");font-weight:400;font-display:swap}`,
      },
    ],
    links: [
      // A built page carries the stylesheet inline (inlineStyles.ts swaps this link for it after
      // prerendering), so the browser leaves it out rather than fetch the same rules again.
      ...(import.meta.env.DEV || import.meta.env.SSR
        ? [{ rel: "stylesheet", href: stylesheet }]
        : []),
      { rel: "icon", href: "/media/inkling-mark.png" },
      { rel: "apple-touch-icon", href: "/icon.png" },
      {
        rel: "preload",
        href: epilogue,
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

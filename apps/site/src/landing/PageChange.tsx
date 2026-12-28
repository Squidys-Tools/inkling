import { useRouter } from "@tanstack/react-router";
import { useEffect } from "react";
import { loadAllStyles } from "../allStyles.ts";

// Following a link to another page is covered by the pixel change. It listens before the router's
// own links, then lets the router swap the page while the screen is hidden.
export function PageChange() {
  const router = useRouter();
  useEffect(() => {
    const onClick = (event: MouseEvent) => {
      if (
        event.defaultPrevented ||
        event.button !== 0 ||
        event.metaKey ||
        event.ctrlKey ||
        event.shiftKey ||
        event.altKey
      )
        return;
      const link = event.target instanceof Element ? event.target.closest("a") : null;
      if (!link || link.target || link.hasAttribute("download")) return;
      const url = new URL(link.href, window.location.href);
      if (url.origin !== window.location.origin || url.pathname.startsWith("/demo")) return;
      if (url.pathname === window.location.pathname) {
        const target = document.getElementById(url.hash.slice(1));
        const page = target?.closest<HTMLElement>("[data-footer-page]");
        if (!target || !page || !(Number(page.style.scale || 1) < 1)) return;
        // Native hash scrolling measures the transformed page. The footer releases
        // that scale during the scroll, which would overshoot by several cards.
        event.preventDefault();
        void router.navigate({ hash: target.id, resetScroll: false, hashScrollIntoView: false });
        const scale = page.style.scale;
        page.style.scale = "1";
        target.scrollIntoView();
        page.style.scale = scale;
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      // The next page may need rules this one left out; fetch them while the change covers it.
      void loadAllStyles();
      void import("./pixelPage.ts").then(({ pixelPage }) => pixelPage(() => {
        const root = document.documentElement;
        root.style.scrollBehavior = "auto";
        router.history.push(`${url.pathname}${url.search}${url.hash}`);
        requestAnimationFrame(() => {
          root.style.scrollBehavior = "";
        });
      }));
    };
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
  }, [router]);
  return null;
}

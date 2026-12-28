import { type KeyboardEvent, useEffect, useState } from "react";

/** A heading counts as current once it has passed this far down from the top of the screen. */
const readingLine = 160;

/** Which section's heading has passed the reading line, for the rail's marker. */
export function useCurrentSection(ids: string[]) {
  const [current, setCurrent] = useState<string | null>(null);
  useEffect(() => {
    let frame = 0;
    const measure = () => {
      frame = 0;
      let found: string | null = null;
      for (const id of ids) {
        const element = document.getElementById(id);
        if (element && element.getBoundingClientRect().top <= readingLine) found = id;
      }
      setCurrent(found);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    measure();
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, [ids]);
  return current;
}

/**
 * Arrow keys, Home and End move focus between the links of the rail list holding the focused
 * link, so a long contents list is quick to walk. Tab still visits every link as usual.
 */
export function stepLinks(event: KeyboardEvent<HTMLElement>) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const target = event.target;
  if (!(target instanceof HTMLAnchorElement)) return;
  const list = target.closest("ul, ol");
  if (!list || !event.currentTarget.contains(list)) return;
  const links = [...list.querySelectorAll<HTMLAnchorElement>("a[href]")];
  const at = links.indexOf(target);
  if (at < 0) return;
  const next =
    event.key === "ArrowDown" || event.key === "ArrowRight"
      ? links[Math.min(at + 1, links.length - 1)]
      : event.key === "ArrowUp" || event.key === "ArrowLeft"
        ? links[Math.max(at - 1, 0)]
        : event.key === "Home"
          ? links[0]
          : event.key === "End"
            ? links.at(-1)
            : undefined;
  if (!next) return;
  event.preventDefault();
  next.focus();
}

/**
 * Scrolls only the sticky rail, never the page, so the current entry stays visible while the
 * reader moves through a document longer than the rail.
 */
export function keepInRail(rail: HTMLElement | null, entry: HTMLElement | null) {
  if (!rail || !entry || rail.scrollHeight <= rail.clientHeight) return;
  const top = entry.getBoundingClientRect().top - rail.getBoundingClientRect().top + rail.scrollTop;
  const bottom = top + entry.offsetHeight;
  const margin = 24;
  if (top - margin < rail.scrollTop) rail.scrollTop = Math.max(0, top - margin);
  else if (bottom + margin > rail.scrollTop + rail.clientHeight)
    rail.scrollTop = bottom + margin - rail.clientHeight;
}

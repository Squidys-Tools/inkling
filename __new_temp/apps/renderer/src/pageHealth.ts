const worthLogging = 1_000;

/** Reports work that froze the page for a second or more; the desktop app keeps warnings in its log. */
export function watchPageStalls() {
  new PerformanceObserver((list) => {
    for (const { duration } of list.getEntries())
      if (duration >= worthLogging)
        console.warn(`The page stopped answering for ${Math.round(duration)} ms`);
  }).observe({ type: "longtask" });
}

import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";

export function flyScroll(section: HTMLElement) {
  gsap.registerPlugin(ScrollTrigger);
  const cards = Array.from(section.querySelectorAll<HTMLElement>("[data-panel]"));
  // Paused browser animations let the compositor interpolate depth without a tween per scroll event.
  const duration = 500,
    spacing = 101;
  const players = cards.map((card) => {
    const depth = card.animate(
      [{ transform: "translateZ(-200vw)" }, { transform: "translateZ(60vw)" }],
      { duration, easing: "cubic-bezier(.446,.05,.551,.95)", fill: "both" },
    );
    const focus = card.animate(
      [
        { opacity: 0, filter: "blur(12px)", easing: "ease-in-out" },
        { offset: 0.44, opacity: 1, filter: "blur(0px)" },
        { offset: 0.72, opacity: 1, filter: "blur(0px)" },
        { opacity: 0, filter: "blur(8px)" },
      ],
      { duration, fill: "both" },
    );
    depth.pause();
    focus.pause();
    return [depth, focus];
  });
  const seek = ({ progress }: ScrollTrigger) => {
    const elapsed = progress * (duration + spacing * (cards.length - 1));
    players.forEach((pair, i) => {
      const time = Math.min(duration, Math.max(0, elapsed - i * spacing));
      for (const player of pair) if (player.currentTime !== time) player.currentTime = time;
    });
  };
  const driver = ScrollTrigger.create({
    trigger: section,
    start: "top 60%",
    end: "clamp(bottom bottom)",
    onRefresh: seek,
    onUpdate: seek,
  });
  seek(driver);
  const titles = Array.from(section.querySelectorAll<HTMLElement>("[data-line]"), (line, i) => {
    const animation = line.animate(
      { transform: ["translateY(120%)", "translateY(0)"] },
      { duration: 701, delay: 350 + i * 100, easing: "cubic-bezier(.251,1,.501,1)", fill: "both" },
    );
    animation.pause();
    return animation;
  });
  const entry = new IntersectionObserver((entries) => {
    if (entries.some((e) => e.isIntersecting)) {
      entry.disconnect();
      titles.forEach((title) => title.play());
    }
  });
  entry.observe(section);
  return () => {
    entry.disconnect();
    driver.kill();
    for (const player of [...players.flat(), ...titles]) player.cancel();
  };
}

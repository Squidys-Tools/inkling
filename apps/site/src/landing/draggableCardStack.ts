import { gsap } from "gsap";

export function draggableCardStack(
  deck: HTMLElement,
  choose: (index: number) => void,
  held: (down: boolean) => void,
) {
  const photos = Array.from(deck.querySelectorAll("figure"));
  const wrap = gsap.utils.wrap(0, photos.length);
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
  let index = 0;
  let grab:
    | { id: number; x: number; y: number; time: number; last: number; speed: number }
    | undefined;
  // `away` is the side the old front card leaves by: the way it was thrown, which a
  // swipe picks freely, since a swipe either way moves on to the next picture.
  function arrange(duration: number, step = 0, away = -step) {
    const width = deck.clientWidth;
    photos.forEach((photo, i) => {
      const slot = wrap(i - index + Math.floor(photos.length / 2)) - Math.floor(photos.length / 2);
      const depth = Math.abs(slot);
      const end = {
        x: width * slot * (depth === 1 ? 0.16 : 0.175),
        y: 0,
        z: -width * 0.465 * depth,
        rotation: slot * 3.5,
        rotationY: 0,
        scale: 1,
        autoAlpha: depth < 2 ? 1 : depth === 2 ? 0.59 : 0,
        zIndex: photos.length - depth,
        transformPerspective: 2.75 * width,
      };
      gsap.killTweensOf(photo);
      if (!duration || reduced.matches) {
        gsap.set(photo, end);
        return;
      }
      if (step && (slot === -step || slot === 0)) {
        const front = slot !== 0;
        gsap.set(photo, { zIndex: photos.length + Number(front) });
        gsap
          .timeline()
          .to(photo, {
            x: width * (front ? away * 0.765 : step * 0.065),
            y: 0,
            z: -width * 0.2325,
            rotationY: front ? away * 44 : -step * 19,
            rotation: (front ? away : step) * 1.75,
            scale: front ? 0.952 : 1,
            autoAlpha: 1,
            duration: duration * 0.45,
            ease: "power2.inOut",
          })
          .set(photo, { zIndex: end.zIndex })
          .to(photo, { ...end, duration: duration * 0.55, ease: "power3.out" });
      } else gsap.to(photo, { ...end, duration, ease: "power3.out" });
    });
  }
  function advance(step: number, duration = 0.64, away = -step) {
    if (grab) return;
    index = wrap(index + step);
    choose(index);
    arrange(duration, step, away);
  }
  const events = new AbortController();
  const options = { signal: events.signal };
  deck.addEventListener(
    "pointerdown",
    (e) => {
      if (grab || !e.isPrimary || e.button !== 0) return;
      deck.setPointerCapture(e.pointerId);
      grab = {
        id: e.pointerId,
        x: e.clientX,
        y: e.clientY,
        time: e.timeStamp,
        last: e.clientX,
        speed: 0,
      };
      held(true);
      const photo = photos[index];
      gsap.killTweensOf(photo);
      gsap.to(photo, {
        z: 0,
        rotationY: 0,
        scale: 1,
        autoAlpha: 1,
        zIndex: photos.length + 2,
        duration: reduced.matches ? 0 : 0.3,
      });
    },
    options,
  );
  deck.addEventListener(
    "pointermove",
    (e) => {
      if (grab?.id !== e.pointerId) return;
      const dx = e.clientX - grab.x;
      const dt = e.timeStamp - grab.time;
      if (dt > 0) {
        grab.speed = (e.clientX - grab.last) / dt;
        grab.time = e.timeStamp;
        grab.last = e.clientX;
      }
      const fraction = gsap.utils.clamp(-1, 1, dx / deck.clientWidth);
      gsap.set(photos[index], { x: dx, y: e.clientY - grab.y, rotation: fraction * 5 });
      if (!reduced.matches) {
        const reveal = Math.abs(fraction);
        gsap.to(photos[wrap(index + 1)], {
          x: deck.clientWidth * (0.16 - 0.12 * reveal),
          z: deck.clientWidth * (-0.465 + 0.29 * reveal),
          rotationY: -19 * reveal,
          duration: 0.1,
          overwrite: true,
        });
      }
    },
    options,
  );
  function release(e: PointerEvent) {
    if (grab?.id !== e.pointerId) return;
    const speed = e.timeStamp - grab.time < 100 ? grab.speed : 0;
    const dx = e.clientX - grab.x;
    grab = undefined;
    held(false);
    const flick = Math.abs(speed) >= 0.48;
    if (e.type !== "pointerup" || (!flick && Math.abs(dx) < deck.clientWidth * 0.18)) {
      arrange(0.24);
      return;
    }
    advance(
      1,
      gsap.utils.clamp(
        0.6,
        1.1,
        1.1 - (Math.abs(dx) / deck.clientWidth) * 0.7 - Math.abs(speed) * 0.05,
      ),
      Math.sign(flick ? speed : dx),
    );
  }
  for (const name of ["pointerup", "lostpointercapture", "pointercancel"] as const)
    deck.addEventListener(name, release, options);
  const resize = new ResizeObserver(() => {
    if (!grab) arrange(0);
  });
  resize.observe(deck);
  arrange(0);
  return {
    advance,
    dispose() {
      resize.disconnect();
      events.abort();
      gsap.killTweensOf(photos);
    },
  };
}

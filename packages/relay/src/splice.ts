import type { Duplex } from "node:stream";

/**
 * Pipes two streams into each other. A side that ends cleanly lets the other flush
 * what it holds and end too; an error or an abrupt close destroys both at once.
 */
export function splice(a: Duplex, b: Duplex, onClosed = () => {}) {
  let open = 2;
  const destroy = () => {
    a.destroy();
    b.destroy();
  };
  for (const [from, to] of [
    [a, b],
    [b, a],
  ] as const) {
    from.on("error", destroy);
    from.once("close", () => {
      if (!from.readableEnded) to.destroy();
      if (--open === 0) onClosed();
    });
    from.pipe(to);
  }
}

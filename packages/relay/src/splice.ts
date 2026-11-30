import type { Duplex } from "node:stream";

/**
 * Pipes a TCP socket and a WebSocket stream into each other. A side that ends cleanly
 * lets the other flush what it holds and end too; an error or an abrupt close destroys
 * both at once.
 */
export function splice(socket: Duplex, remote: Duplex, onClosed = () => {}) {
  let open = 2;
  const destroy = () => {
    socket.destroy();
    remote.destroy();
  };
  for (const [from, to] of [
    [socket, remote],
    [remote, socket],
  ] as const) {
    from.on("error", destroy);
    from.once("close", () => {
      if (!from.readableEnded) to.destroy();
      if (--open === 0) onClosed();
    });
    from.pipe(to);
  }
  // A WebSocket cannot half-close: once it has ended, nothing more can cross, so the
  // socket goes as soon as it has flushed, even if its peer never hangs up.
  // What the peer still sends, such as its TLS close_notify, is dropped, not written
  // to the closed WebSocket, whose error would cut the flush short.
  remote.once("end", () => {
    socket.unpipe(remote);
    socket.resume();
    if (socket.writableFinished || socket.destroyed) destroy();
    else socket.once("finish", destroy);
  });
}

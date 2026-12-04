import {
  type FromBrowser,
  type FromLibrary,
  maxSignalBytes,
  parseSignalData,
  type ToBrowser,
  type ToLibrary,
} from "@inkling/contracts/signal";

export type Member = { role: "library" } | { role: "browser"; peer: string };

/** A room's sockets as the host sees them, so the Worker and the dev server share one set of rules. */
export type Room<S> = {
  members(): Iterable<readonly [S, Member]>;
  send(socket: S, message: ToLibrary | ToBrowser): void;
  close(socket: S, code: number, reason: string): void;
};

/** Enough for a few devices at once; a link shared further than that is a mistake. */
const maxBrowsers = 8;

const replaced = 4000;
const full = 4001;
const malformed = 4002;

function libraryOf<S>(room: Room<S>, except?: S) {
  for (const [socket, member] of room.members())
    if (member.role === "library" && socket !== except) return socket;
  return undefined;
}

function browsersOf<S>(room: Room<S>, except?: S) {
  const browsers: Array<readonly [S, string]> = [];
  for (const [socket, member] of room.members())
    if (member.role === "browser" && socket !== except) browsers.push([socket, member.peer]);
  return browsers;
}

/** Whether a browser may join; the host checks before it accepts the socket. */
export const hasRoomForBrowser = <S>(room: Room<S>) => browsersOf(room).length < maxBrowsers;

/** Call after `socket` is in `members()`. A newer library replaces an older one, as after a restart. */
export function join<S>(room: Room<S>, socket: S, member: Member) {
  if (member.role === "library") {
    for (const [other, otherMember] of room.members())
      if (other !== socket && otherMember.role === "library")
        room.close(other, replaced, "Another copy of this library connected.");
    for (const [browser, peer] of browsersOf(room)) {
      room.send(browser, { type: "library", online: true });
      room.send(socket, { type: "joined", peer });
    }
    return;
  }
  if (browsersOf(room, socket).length >= maxBrowsers)
    return room.close(socket, full, "Too many devices are connected to this library.");
  const library = libraryOf(room, socket);
  room.send(socket, { type: "library", online: library !== undefined });
  if (library !== undefined) room.send(library, { type: "joined", peer: member.peer });
}

/** Passes one handshake step to the other side; anything malformed closes the sender. */
export function receive<S>(room: Room<S>, socket: S, member: Member, text: string) {
  const message = text.length <= maxSignalBytes ? parse(text) : null;
  const data = message ? parseSignalData(message.data) : null;
  if (!message || message.type !== "signal" || !data)
    return room.close(socket, malformed, "Not a signaling message.");
  if (member.role === "browser") {
    const library = libraryOf(room, socket);
    if (library !== undefined) room.send(library, { type: "signal", peer: member.peer, data });
    return;
  }
  const peer = (message as Partial<FromLibrary>).peer;
  for (const [browser, browserPeer] of browsersOf(room))
    if (browserPeer === peer) room.send(browser, { type: "signal", data });
}

/** Call once `socket` has gone; `members()` may still list it. */
export function leave<S>(room: Room<S>, socket: S, member: Member) {
  if (member.role === "library") {
    if (libraryOf(room, socket) !== undefined) return;
    for (const [browser] of browsersOf(room, socket))
      room.send(browser, { type: "library", online: false });
    return;
  }
  const library = libraryOf(room, socket);
  if (library !== undefined) room.send(library, { type: "left", peer: member.peer });
}

function parse(text: string) {
  try {
    const value: unknown = JSON.parse(text);
    return typeof value === "object" && value !== null ? (value as Partial<FromBrowser>) : null;
  } catch {
    return null;
  }
}

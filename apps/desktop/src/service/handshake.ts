import type { SocketPort } from "@inkling/rpc-electron/socket-port";
import { createHmac, randomBytes, timingSafeEqual } from "node:crypto";

const roles = ["host", "library", "agent"] as const;
/**
 * What a connection is for: the app's own calls to the service, the library's RPC, or an AI
 * tool's calls.
 */
export type Role = (typeof roles)[number];

export type ServiceIdentity = {
  /** Which build of inkling runs the service. An app from another build replaces it. */
  build: string;
  pid: number;
};

/** A self-hosted library runs for its browsers, so no app may stop or replace it. */
export class LibraryServedElsewhere extends Error {
  constructor() {
    super(
      "This library is open in a self-hosted inkling. Stop that one, then quit and open inkling again.",
    );
  }
}

const timeoutMillis = 5_000;
const nonce = () => randomBytes(32).toString("hex");
const proof = (token: string, side: "service" | "app", first: string, second: string) =>
  createHmac("sha256", token).update(`${side}:${first}:${second}`).digest("hex");
const matches = (given: unknown, expected: string) =>
  typeof given === "string" &&
  given.length === expected.length &&
  timingSafeEqual(Buffer.from(given), Buffer.from(expected));

async function receive(port: SocketPort) {
  const timer = setTimeout(() => port.close(), timeoutMillis);
  try {
    return ((await port.receive()) ?? {}) as Record<string, unknown>;
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Each end proves it holds the token without sending it, so a program that took the
 * socket's name learns nothing it can use. These messages are the one part every
 * version keeps, so a new app can still ask an old service to stop.
 */
export async function acceptConnection(
  port: SocketPort,
  token: string,
  identity: ServiceIdentity,
): Promise<Role | null> {
  const hello = await receive(port);
  const { nonce: theirs } = hello;
  const role = roles.find((known) => known === hello.role);
  if (!role || typeof theirs !== "string") return null;
  const ours = nonce();
  port.postMessage({ nonce: ours, proof: proof(token, "service", theirs, ours), ...identity });
  const answer = await receive(port);
  if (!matches(answer.proof, proof(token, "app", ours, theirs))) return null;
  port.trust();
  port.postMessage({ welcome: true });
  return role;
}

export async function greetService(
  port: SocketPort,
  token: string,
  role: Role,
): Promise<ServiceIdentity> {
  const ours = nonce();
  port.postMessage({ role, nonce: ours });
  const challenge = await receive(port);
  const theirs = challenge.nonce;
  if (
    typeof theirs !== "string" ||
    !matches(challenge.proof, proof(token, "service", ours, theirs))
  )
    throw new Error("what answered is not this library's service");
  port.trust();
  port.postMessage({ proof: proof(token, "app", theirs, ours) });
  const answer = await receive(port);
  if (answer.selfHosted === true) throw new LibraryServedElsewhere();
  if (answer.welcome !== true) throw new Error("the service refused the app");
  return { build: String(challenge.build), pid: Number(challenge.pid) };
}

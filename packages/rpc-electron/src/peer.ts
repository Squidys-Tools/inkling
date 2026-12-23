import type { Port } from "./server.ts";

/** The calls one end answers, by name. */
export type Calls = Record<string, (input: never) => unknown>;

type Message =
  | { type: "call"; id: number; name: string; input: unknown }
  | { type: "return"; id: number; value?: unknown; error?: string };

export type Peer<Remote extends Calls> = ReturnType<typeof createPeer<Remote>>;

/**
 * Two processes calling each other over one port: each answers its own `handlers`
 * and calls the other's. For what is not the library's RPC, such as the service
 * asking the app to show a dialog.
 */
export function createPeer<Remote extends Calls>(port: Port, handlers: Calls) {
  const pending = new Map<number, ReturnType<typeof Promise.withResolvers<unknown>>>();
  const closed = Promise.withResolvers<void>();
  let open = true;
  let nextId = 0;

  const answer = async ({ id, name, input }: Extract<Message, { type: "call" }>) => {
    try {
      const handler = Object.hasOwn(handlers, name) ? handlers[name] : undefined;
      if (!handler) throw new Error(`no call named ${name}`);
      port.postMessage({ type: "return", id, value: await handler(input as never) });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      port.postMessage({ type: "return", id, error: message });
    }
  };
  const receive = ({ data }: { data: unknown }) => {
    const message = data as Message;
    if (message.type === "call") return void answer(message);
    const call = pending.get(message.id);
    pending.delete(message.id);
    if (message.error !== undefined) call?.reject(new Error(message.error));
    else call?.resolve(message.value);
  };
  port.on("message", receive);
  port.on("close", () => {
    open = false;
    for (const call of pending.values()) call.reject(new Error("the connection closed"));
    pending.clear();
    closed.resolve();
  });
  port.start();

  return {
    /** Settles when the other end is gone, however it went. */
    closed: closed.promise,
    call<Name extends keyof Remote & string>(
      name: Name,
      ...[input]: Parameters<Remote[Name]>
    ): Promise<Awaited<ReturnType<Remote[Name]>>> {
      if (!open) return Promise.reject(new Error("the connection closed"));
      const call = Promise.withResolvers<unknown>();
      const id = nextId++;
      pending.set(id, call);
      port.postMessage({ type: "call", id, name, input });
      return call.promise as Promise<Awaited<ReturnType<Remote[Name]>>>;
    },
    close: () => port.close(),
  };
}

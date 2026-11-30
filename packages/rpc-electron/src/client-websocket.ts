import { Effect, Layer } from "effect";
import { RpcClient, RpcSerialization } from "effect/rpc";
import { Socket } from "effect/socket";

/**
 * The client protocol over one browser WebSocket. It never redials: the caller
 * watches the socket's `close` and opens a new connection, as it does for a port.
 */
export const layerWebSocket = (socket: WebSocket) =>
  RpcClient.layerProtocolSocket().pipe(
    Layer.provide(
      Layer.effect(Socket.Socket)(
        Socket.fromWebSocket(Effect.succeed(socket), { disableReconnects: true }),
      ),
    ),
    Layer.provide(RpcSerialization.layerJson),
  );

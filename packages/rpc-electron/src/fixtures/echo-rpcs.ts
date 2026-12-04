import { Schema } from "effect";
import { Rpc, RpcGroup } from "effect/rpc";

export class Echo extends RpcGroup.make(
  Rpc.make("echo", {
    payload: { bytes: Schema.Uint8Array },
    success: Schema.Struct({ bytes: Schema.Uint8Array, length: Schema.Number }),
  }),
  Rpc.make("hang"),
) {}

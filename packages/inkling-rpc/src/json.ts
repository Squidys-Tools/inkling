import { fromJson, type JsonValue } from "@bufbuild/protobuf";
import {
  type ListCardsResponse,
  ListCardsResponseSchema,
} from "./gen/dev/getinkling/v1/library_pb.ts";

/** Reads a `ListCards` answer that came over Connect's JSON encoding, such as a request made before the client existed. */
export function listCardsResponseFromJson(json: unknown): ListCardsResponse {
  return fromJson(ListCardsResponseSchema, json as JsonValue, { ignoreUnknownFields: true });
}

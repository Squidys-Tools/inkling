import { UNSUPPORTED_IMAGE_ERROR } from "@inkling/contracts";
import { Effect, Schema } from "effect";
import { SqlError } from "effect/sql/SqlError";

// The renderer shows these messages verbatim, so their wording is part of the contract.
class StorageError extends Schema.TaggedError<StorageError>()("StorageError", {
  message: Schema.String,
  code: Schema.optional(Schema.Literal(UNSUPPORTED_IMAGE_ERROR)),
}) {}

export const invalidInput = (detail: string) =>
  new StorageError({ message: `invalid storage input: ${detail}` });

export const itemNotFound = (id: string) => new StorageError({ message: `item not found: ${id}` });

export const spaceNotFound = (id: string) =>
  new StorageError({ message: `space not found: ${id}` });

export const storageFailure = (message: string) => new StorageError({ message });

/** Inspection rejects the bytes themselves, so capture may choose a non-image fallback. */
export const unsupportedImageInput = (cause: unknown) =>
  new StorageError({ message: errorMessage(cause), code: UNSUPPORTED_IMAGE_ERROR });

export const storageErrorCode = (cause: unknown) =>
  cause instanceof StorageError ? cause.code : undefined;

// Wraps a promise from node:fs, sharp, or a model so its rejection stays a typed failure.
export const attempt = <A>(evaluate: (signal: AbortSignal) => PromiseLike<A>) =>
  Effect.tryPromise({ try: evaluate, catch: (cause) => cause });

// SqlError's own message is a generic summary; the SQLite message is on its cause.
export function errorMessage(error: unknown): string {
  if (error instanceof SqlError) {
    const cause = error.reason.cause;
    return cause instanceof Error ? cause.message : error.message;
  }
  return error instanceof Error ? error.message : String(error);
}

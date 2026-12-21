import { log, type LogLevel } from "@inkling/contracts/log";
import { scrub } from "@inkling/contracts/log-text";
import { Cause, Logger } from "effect";

const levels: Partial<Record<string, LogLevel>> = { Fatal: "error", Error: "error", Warn: "warn" };

/** Sends what Effect logs in a utility process to the app's log. */
export const layerLog = Logger.layer([
  Logger.make(({ logLevel, message, cause }) => {
    const event = scrub([message].flat().map(String).join(" "));
    const error = cause.reasons.length > 0 ? Cause.squash(cause) : undefined;
    log(levels[logLevel] ?? "info", event, {}, error);
  }),
]);

import { Database } from "bun:sqlite";

// Bun uses the system's SQLite on macOS, which leaves out what the TypeScript library needs.
if (process.platform === "darwin")
  Database.setCustomSQLite("/opt/homebrew/opt/sqlite/lib/libsqlite3.dylib");

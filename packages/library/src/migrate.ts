import { openDatabase } from "./storage/schema.ts";

// Makes the library whose path is the last argument, or brings it to this schema. The Rust
// library service runs this, so the migrations stay in one place while both services exist.
openDatabase(process.argv.at(-1)!).db.close();

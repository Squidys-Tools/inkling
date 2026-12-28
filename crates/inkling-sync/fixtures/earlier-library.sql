-- A library as inkling 0.1.x (schema version 15) kept it, cut to the tables that are read.
-- Every row is made up.
PRAGMA user_version = 15;
CREATE TABLE items (
  id TEXT PRIMARY KEY NOT NULL,
  kind TEXT NOT NULL,
  title TEXT,
  description TEXT,
  body TEXT NOT NULL DEFAULT '',
  body_format TEXT NOT NULL DEFAULT 'md',
  note TEXT NOT NULL DEFAULT '',
  source_url TEXT,
  source_label TEXT,
  local_asset_path TEXT,
  thumbnail_path TEXT,
  ocr_text TEXT NOT NULL DEFAULT '',
  metadata TEXT NOT NULL DEFAULT '{}',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0,
  favorite INTEGER NOT NULL DEFAULT 0,
  url_key TEXT, content_hash TEXT, content_fingerprint TEXT
);
CREATE TABLE spaces (
  id TEXT PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  color TEXT NOT NULL DEFAULT 'blue',
  query TEXT NOT NULL DEFAULT '{}',
  kind TEXT NOT NULL DEFAULT 'smart',
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE space_items (space_id TEXT NOT NULL, item_id TEXT NOT NULL, added_at INTEGER NOT NULL, PRIMARY KEY (space_id, item_id));
CREATE TABLE space_exclusions (space_id TEXT NOT NULL, item_id TEXT NOT NULL, excluded_at INTEGER NOT NULL, PRIMARY KEY (space_id, item_id));
CREATE TABLE item_colors (item_id TEXT NOT NULL, family TEXT NOT NULL, coverage REAL NOT NULL, PRIMARY KEY (item_id, family));
CREATE TABLE jobs (id TEXT PRIMARY KEY NOT NULL, item_id TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', created_at INTEGER NOT NULL);

INSERT INTO items (id, kind, title, description, body, created_at, updated_at) VALUES
  ('note-1', 'note', 'Sourdough', 'Sourdough Feed the starter daily.', '# Sourdough

Feed the starter daily.', 1000, 1000);
INSERT INTO items (id, kind, title, description, source_label, metadata, created_at, updated_at) VALUES
  ('quote-1', 'quote', 'Stay curious.', 'A. Person', 'A. Person', '{"quoteText":"Stay curious.","attribution":"A. Person"}', 2000, 2000);
INSERT INTO items (id, kind, title, source_url, source_label, metadata, created_at, updated_at) VALUES
  ('url-1', 'url', 'An article', 'https://example.com/article', 'example.com', '{"text":"Readable words about marmalade.","html":"<p onclick=\"x()\">Readable words about marmalade.</p><script>x()</script>"}', 3000, 3000);
INSERT INTO items (id, kind, title, local_asset_path, metadata, created_at, updated_at) VALUES
  ('image-1', 'image', 'shot.png', 'assets/items/image-1/shot.png', '{"fileName":"shot.png","mimeType":"image/png"}', 4000, 4000);
INSERT INTO items (id, kind, description, body, created_at, updated_at, archived) VALUES
  ('binned-1', 'note', 'Thrown away', 'Thrown away', 5000, 5000, 1);

INSERT INTO spaces VALUES ('pile-1', 'Keepers', 'orange', '{}', 'regular', 1, 6000, 6000);
INSERT INTO spaces VALUES ('smart-1', 'Pictures', 'blue', '{"kind":"image"}', 'smart', 2, 7000, 7000);
INSERT INTO space_items VALUES ('pile-1', 'image-1', 8000), ('pile-1', 'note-1', 8000);
INSERT INTO space_exclusions VALUES ('smart-1', 'image-1', 9000);
INSERT INTO item_colors VALUES ('image-1', 'red', 0.9);
INSERT INTO jobs VALUES ('job-1', 'url-1', 'enrich_url', 'pending', 3000);
INSERT INTO jobs VALUES ('job-2', 'note-1', 'generate_embedding', 'pending', 1000);

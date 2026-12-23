-- Where items of the library came from: a folder, a git address, or Lodestone itself.
CREATE TABLE library_sources (
    id           TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    kind         TEXT NOT NULL,
    -- The folder or the git address. Empty for what comes with Lodestone.
    address      TEXT NOT NULL,
    name         TEXT NOT NULL,
    -- The commit it was read from.
    revision     TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE (workspace_id, kind, address)
);

-- An item as its source had it when it was taken over. The item can be changed since: the three together
-- tell whose change is new.
CREATE TABLE library_origins (
    item_id   TEXT PRIMARY KEY NOT NULL REFERENCES library_items(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL REFERENCES library_sources(id) ON DELETE CASCADE,
    -- Its name in the source.
    name      TEXT NOT NULL,
    body      TEXT NOT NULL
);
CREATE INDEX idx_library_origins_source ON library_origins(source_id);

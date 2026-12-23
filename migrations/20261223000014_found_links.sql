-- Links that the files of the projects speak for. The user keeps or dismisses each one. A row stays after that, so
-- that the same one is not suggested again.
CREATE TABLE found_links (
    id         TEXT PRIMARY KEY NOT NULL,
    from_id    TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    to_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    -- What stays the same when it is found again, although the title can change.
    key        TEXT NOT NULL,
    title      TEXT NOT NULL,
    why        TEXT NOT NULL,
    -- 'open', 'kept' or 'dismissed'.
    state      TEXT NOT NULL DEFAULT 'open',
    created_at INTEGER NOT NULL,
    UNIQUE (from_id, to_id, kind, key)
);
CREATE INDEX idx_found_links_to ON found_links(to_id);

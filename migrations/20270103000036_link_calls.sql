-- What stands behind a link: every use with its file and line, as JSON. The last look is kept, so that the next one can say
-- what is gone since then.
CREATE TABLE link_calls (
    link_id   TEXT PRIMARY KEY NOT NULL REFERENCES project_links(id) ON DELETE CASCADE,
    calls     TEXT NOT NULL,
    looked_at INTEGER NOT NULL
);

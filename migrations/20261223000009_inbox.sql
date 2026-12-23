-- What was dropped into the Inbox of a workspace.
CREATE TABLE inbox_drops (
    id           TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    state        TEXT NOT NULL DEFAULT 'unread',
    -- What the user should know, such as a file that was left out: a list as JSON.
    notes        TEXT NOT NULL DEFAULT '[]',
    -- Why reading it failed the last time.
    problem      TEXT,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_inbox_drops_workspace ON inbox_drops(workspace_id);

-- The parts of a drop: a text without the secrets that were found, or the bytes of a picture or a PDF. They
-- are deleted when every proposal is decided.
CREATE TABLE inbox_material (
    drop_id    TEXT NOT NULL REFERENCES inbox_drops(id) ON DELETE CASCADE,
    place      INTEGER NOT NULL,
    name       TEXT NOT NULL,
    -- NULL for a text.
    media_type TEXT,
    content    BLOB NOT NULL,
    PRIMARY KEY (drop_id, place)
);

CREATE TABLE inbox_proposals (
    id         TEXT PRIMARY KEY NOT NULL,
    drop_id    TEXT NOT NULL REFERENCES inbox_drops(id) ON DELETE CASCADE,
    place      INTEGER NOT NULL,
    state      TEXT NOT NULL DEFAULT 'open',
    -- What it says, as JSON.
    draft      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_inbox_proposals_drop ON inbox_proposals(drop_id, place);

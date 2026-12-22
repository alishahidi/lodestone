-- A line for each content a file had, not only for the last one: a branch, a revert or a move
-- brings an old content back.
CREATE TABLE file_purposes_new (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path       TEXT NOT NULL,
    content_id TEXT NOT NULL,
    purpose    TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, path, content_id)
);
INSERT INTO file_purposes_new (project_id, path, content_id, purpose, updated_at)
SELECT project_id, path, content_id, purpose, updated_at FROM file_purposes;
DROP TABLE file_purposes;
ALTER TABLE file_purposes_new RENAME TO file_purposes;

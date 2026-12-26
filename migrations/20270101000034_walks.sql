-- Requests that are worked through step by step. The steps are one text: they are only read and written together.
CREATE TABLE walks (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    walk       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_walks_project ON walks(project_id, created_at);

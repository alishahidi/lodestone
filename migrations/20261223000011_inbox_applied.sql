-- One project depends on another. Each row is one thing that somebody agreed on, so two projects can have more
-- than one.
CREATE TABLE project_links (
    id         TEXT PRIMARY KEY NOT NULL,
    -- The project that gives something, and the one that uses it.
    from_id    TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    to_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    note       TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_project_links_from ON project_links(from_id);
CREATE INDEX idx_project_links_to ON project_links(to_id);

-- Work that somebody asked for and that is not planned yet. It is no task: nobody has looked at the code, so it has
-- no scope, and nothing may start it.
CREATE TABLE task_drafts (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    description TEXT NOT NULL,
    -- A list as JSON.
    done_when   TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_task_drafts_project ON task_drafts(project_id);

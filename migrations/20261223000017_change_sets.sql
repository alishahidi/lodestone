-- One request for several projects of a workspace.
CREATE TABLE change_sets (
    id           TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    request      TEXT NOT NULL,
    title        TEXT NOT NULL DEFAULT '',
    -- What the projects agree on. Each task is told it.
    contract     TEXT NOT NULL DEFAULT '',
    -- Why the last planning failed.
    problem      TEXT,
    -- Grows with every change, so that nobody approves what they have not seen.
    version      INTEGER NOT NULL DEFAULT 1,
    planned_at   INTEGER,
    approved_at  INTEGER,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_change_sets_workspace ON change_sets(workspace_id);

-- What it means for each project that the user chose.
CREATE TABLE change_set_parts (
    change_set_id TEXT NOT NULL REFERENCES change_sets(id) ON DELETE CASCADE,
    project_id    TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    position      INTEGER NOT NULL,
    why           TEXT NOT NULL DEFAULT '',
    plan          TEXT, -- the task as JSON, or nothing when the project stays as it is
    in_circle     INTEGER NOT NULL DEFAULT 0,
    task_id       TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    PRIMARY KEY (change_set_id, project_id)
);
CREATE INDEX idx_change_set_parts_project ON change_set_parts(project_id);
CREATE INDEX idx_change_set_parts_task ON change_set_parts(task_id);

-- Which part must be done before another one.
CREATE TABLE change_set_waits (
    change_set_id TEXT NOT NULL,
    project_id    TEXT NOT NULL,
    waits_for_id  TEXT NOT NULL,
    PRIMARY KEY (change_set_id, project_id, waits_for_id),
    FOREIGN KEY (change_set_id, project_id) REFERENCES change_set_parts(change_set_id, project_id) ON DELETE CASCADE,
    FOREIGN KEY (change_set_id, waits_for_id) REFERENCES change_set_parts(change_set_id, project_id) ON DELETE CASCADE
);
CREATE INDEX idx_change_set_waits_for ON change_set_waits(change_set_id, waits_for_id);

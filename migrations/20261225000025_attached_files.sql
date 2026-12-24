-- What the user attached to a request: a text without the secrets that were found, or the bytes of a picture or a PDF.
CREATE TABLE attached_files (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Where the request is written: one of these three.
    project_id    TEXT REFERENCES projects(id) ON DELETE CASCADE,
    workspace_id  TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
    change_set_id TEXT REFERENCES change_sets(id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    -- NULL for a text.
    media_type    TEXT,
    content       BLOB NOT NULL,
    -- 1 once the request became tasks: a new request begins without it.
    given         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_attached_files_project ON attached_files(project_id);
CREATE INDEX idx_attached_files_workspace ON attached_files(workspace_id);
CREATE INDEX idx_attached_files_change_set ON attached_files(change_set_id);

-- Which task is told which file.
CREATE TABLE task_files (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    file_id INTEGER NOT NULL REFERENCES attached_files(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, file_id)
);
CREATE INDEX idx_task_files_file ON task_files(file_id);

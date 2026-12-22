-- What the files of a task were after each step that changed them. The files are commits that only the
-- task's folder knows, so they go with it. The order of the rows is the order in which they were made.
CREATE TABLE checkpoints (
    id         TEXT PRIMARY KEY NOT NULL,
    task_id    TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    run_id     TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    attempt    INTEGER NOT NULL,
    commit_sha TEXT NOT NULL,
    call       TEXT,
    message    TEXT,
    files      TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_checkpoints_task ON checkpoints(task_id);
CREATE INDEX idx_checkpoints_run ON checkpoints(run_id);

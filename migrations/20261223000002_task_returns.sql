-- A task whose files were put back to a checkpoint, until the next session has really begun there.
CREATE TABLE task_returns (
    task_id       TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    checkpoint_id TEXT NOT NULL REFERENCES checkpoints(id) ON DELETE CASCADE,
    how           TEXT NOT NULL,
    -- The files as the last session knows them.
    known_sha     TEXT NOT NULL,
    -- 0 while the files are not all put back yet: something came in between.
    put_back      INTEGER NOT NULL DEFAULT 0
);

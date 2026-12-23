-- A task that was resumed and whose work goes on in its folder, until a session has really begun there.
CREATE TABLE task_resumes (
    task_id    TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    -- The paused session. Without it a new one goes on: the last attempt was over.
    session_id TEXT
);

-- Until now only the reason of a task said so.
INSERT INTO task_resumes (task_id, session_id)
SELECT t.id, (SELECT r.session_id FROM runs r
              WHERE r.task_id = t.id AND r.kind = 'execute'
              ORDER BY r.started_at DESC, r.rowid DESC LIMIT 1)
FROM tasks t
WHERE t.status = 'ready' AND t.status_reason LIKE 'It goes on where it was paused%';

-- The snapshot with the files as they were before they went back, and when that was.
ALTER TABLE task_returns ADD COLUMN from_sha TEXT NOT NULL DEFAULT '';
ALTER TABLE task_returns ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;
UPDATE task_returns SET from_sha = known_sha;

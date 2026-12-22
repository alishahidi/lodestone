-- What the user says to the session that works on a task. A session reads a message after the step that
-- runs. One that nobody read yet waits for the next session of the task.
CREATE TABLE task_messages (
    id       TEXT PRIMARY KEY NOT NULL,
    task_id  TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    text     TEXT NOT NULL,
    sent_at  INTEGER NOT NULL,
    heard_at INTEGER
);
CREATE INDEX idx_task_messages_task ON task_messages(task_id);

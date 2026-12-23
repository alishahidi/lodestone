-- What a task of one project tells a linked project. It waits for the next task there that starts.
CREATE TABLE project_messages (
    id           TEXT PRIMARY KEY NOT NULL,
    from_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    to_id        TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    -- The task whose session wrote it. What it says is true only when that task is done.
    task_id      TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    text         TEXT NOT NULL,
    sent_at      INTEGER NOT NULL,
    dismissed_at INTEGER
);
CREATE INDEX idx_project_messages_to ON project_messages(to_id);
CREATE INDEX idx_project_messages_from ON project_messages(from_id);
CREATE INDEX idx_project_messages_task ON project_messages(task_id);

-- The tasks of the receiving project whose sessions were told a message.
CREATE TABLE project_message_readers (
    message_id TEXT NOT NULL REFERENCES project_messages(id) ON DELETE CASCADE,
    task_id    TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    told_at    INTEGER NOT NULL,
    PRIMARY KEY (message_id, task_id)
);
CREATE INDEX idx_project_message_readers_task ON project_message_readers(task_id);

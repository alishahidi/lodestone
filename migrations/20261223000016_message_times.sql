-- When a message of a task was what the task says. It ends when newer words take its place, when the session takes it
-- back, and when the work goes back to a checkpoint from before. It begins anew when the work goes forward again.
CREATE TABLE project_message_times (
    message_id TEXT NOT NULL REFERENCES project_messages(id) ON DELETE CASCADE,
    from_at    INTEGER NOT NULL,
    until_at   INTEGER
);
CREATE INDEX idx_project_message_times ON project_message_times(message_id);
INSERT INTO project_message_times (message_id, from_at, until_at) SELECT id, sent_at, NULL FROM project_messages;

-- The message of another project that the user passes on with these words. Its task was told it when a session read them.
ALTER TABLE task_messages ADD COLUMN passes_on TEXT REFERENCES project_messages(id) ON DELETE SET NULL;

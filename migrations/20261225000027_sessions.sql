-- The sessions of tools that work in the folder of a task. They stand here by themselves: a run is what Lodestone paid
-- for, a session can also belong to the user.
CREATE TABLE sessions (
    id           TEXT PRIMARY KEY NOT NULL,
    task_id      TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    -- Which program it is, such as 'claude_code'.
    tool         TEXT NOT NULL,
    -- How that program calls it. Not known before it began.
    tool_session TEXT,
    folder       TEXT NOT NULL,
    state        TEXT NOT NULL,
    holder       TEXT NOT NULL,
    -- The run that stands for it.
    run_id       TEXT REFERENCES runs(id) ON DELETE SET NULL,
    -- The process, while the user holds it.
    pid          INTEGER,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_sessions_task ON sessions(task_id);
-- Two never write in one folder.
CREATE UNIQUE INDEX idx_sessions_one_holder ON sessions(task_id) WHERE holder <> 'nobody';
-- Who an event is from: Lodestone, a session, or the user in a terminal.
ALTER TABLE events ADD COLUMN source TEXT NOT NULL DEFAULT 'lodestone';

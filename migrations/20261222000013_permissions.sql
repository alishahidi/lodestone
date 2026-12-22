-- What a session wants to do and only the user can judge. The program that Claude Code asks writes
-- a row and waits for its answer. One of a run that has ended is over, whatever is here.
CREATE TABLE permissions (
    id          TEXT PRIMARY KEY NOT NULL,
    run_id      TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    tool        TEXT NOT NULL,
    what        TEXT NOT NULL,
    why         TEXT NOT NULL,
    asked_at    INTEGER NOT NULL,
    until       INTEGER NOT NULL,
    answer      TEXT,
    answered_at INTEGER
);
CREATE INDEX idx_permissions_run ON permissions(run_id);

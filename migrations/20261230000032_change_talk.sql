-- What the user asked to change in the plan of a change set, and what Claude Code said to it. It goes with a plan that is
-- made anew.
CREATE TABLE change_set_talk (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    change_set_id TEXT NOT NULL REFERENCES change_sets(id) ON DELETE CASCADE,
    wish          TEXT NOT NULL,
    answer        TEXT NOT NULL,
    created_at    INTEGER NOT NULL
);
CREATE INDEX idx_change_set_talk ON change_set_talk(change_set_id);

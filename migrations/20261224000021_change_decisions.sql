-- A decision that has begun and is not noted yet: git changes first, then the database. Lodestone can be killed in between.
ALTER TABLE change_set_parts ADD COLUMN deciding TEXT CHECK (deciding IN ('roll_back', 'bring_back'));

-- Tasks of an approved change set in a project that was at work on everything: approving starts nothing, so they wait
-- until the user starts them or the project.
CREATE TABLE held_tasks (
    task_id    TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE
);
CREATE INDEX idx_held_tasks_project ON held_tasks(project_id);

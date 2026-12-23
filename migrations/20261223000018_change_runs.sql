-- When the user started the tasks of a change set together. A project that waits for tasks of other projects goes on
-- by itself then.
ALTER TABLE change_sets ADD COLUMN started_at INTEGER;

-- While a project has some of these, it starts no other task of its own: the user did not ask for the others.
CREATE TABLE chosen_tasks (
    task_id    TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE
);
CREATE INDEX idx_chosen_tasks_project ON chosen_tasks(project_id);

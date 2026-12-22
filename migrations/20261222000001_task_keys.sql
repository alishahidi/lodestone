-- Task keys such as BIL-32: a prefix per project and a number per task.

-- Empty only until the store fills it from the project's name, right after this migration.
ALTER TABLE projects ADD COLUMN key_prefix TEXT NOT NULL DEFAULT '';
-- Only ever goes up, so the number of a deleted task is never used again.
ALTER TABLE projects ADD COLUMN next_task_number INTEGER NOT NULL DEFAULT 1;
ALTER TABLE tasks ADD COLUMN number INTEGER NOT NULL DEFAULT 0;

-- Existing tasks are numbered in the order they were added.
UPDATE tasks SET number =
    (SELECT COUNT(*) FROM tasks o WHERE o.project_id = tasks.project_id AND o.rowid <= tasks.rowid);
UPDATE projects SET next_task_number =
    (SELECT COUNT(*) + 1 FROM tasks t WHERE t.project_id = projects.id);

CREATE UNIQUE INDEX idx_projects_key_prefix ON projects(workspace_id, key_prefix) WHERE key_prefix <> '';
CREATE UNIQUE INDEX idx_tasks_number ON tasks(project_id, number);

-- The one place that says how a key is written.
CREATE VIEW task_keys AS
    SELECT t.id AS task_id, p.key_prefix || '-' || t.number AS task_key
    FROM tasks t JOIN projects p ON p.id = t.project_id;

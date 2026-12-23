-- A link has a short name, such as the package or the API it is about, beside what the two projects agreed on.
ALTER TABLE project_links ADD COLUMN title TEXT NOT NULL DEFAULT '';
UPDATE project_links SET title = trim(substr(trim(note), 1, min(120, instr(trim(note) || char(10), char(10)) - 1)));
-- What was only a name moves there. Nothing longer is shortened.
UPDATE project_links SET note = '' WHERE trim(note) = title;

-- The tasks that touch what two projects agreed on. The user says which.
CREATE TABLE project_link_tasks (
    link_id TEXT NOT NULL REFERENCES project_links(id) ON DELETE CASCADE,
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (link_id, task_id)
);
CREATE INDEX idx_project_link_tasks_task ON project_link_tasks(task_id);

-- How much is done around the work on a task: `plan`, `normal`, `quick` or `quick_checked`.
ALTER TABLE tasks ADD COLUMN way TEXT NOT NULL DEFAULT 'plan';

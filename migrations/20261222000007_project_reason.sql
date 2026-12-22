-- Why the project has its status, for people: for example why its work is paused.
ALTER TABLE projects ADD COLUMN status_reason TEXT;

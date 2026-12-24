-- Where the work of a branch goes, when the user chose it. It can be another branch than the one it started from.
ALTER TABLE project_branches ADD COLUMN target TEXT;
ALTER TABLE project_branches ADD COLUMN target_at INTEGER;

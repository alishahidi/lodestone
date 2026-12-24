-- Finished work comes into the user's own folder, whatever plan it is from. An empty branch is the one that is checked out
-- when the work begins. Plans that made commits on a branch of their own keep it.
UPDATE milestones SET plan = 'old:' || project_id || ':' || branch WHERE plan IS NULL;
UPDATE milestones SET branch = ''
WHERE in_folder = 0
  AND NOT EXISTS (
    SELECT 1 FROM milestones o JOIN tasks t ON t.milestone_id = o.id
    WHERE o.project_id = milestones.project_id AND o.branch = milestones.branch AND t.commit_sha IS NOT NULL)
  AND NOT EXISTS (
    SELECT 1 FROM project_branches b
    WHERE b.project_id = milestones.project_id AND b.name = milestones.branch AND b.is_users = 1);
ALTER TABLE milestones DROP COLUMN in_folder;

-- A merge with places that do not fit, while the user decides about them.
CREATE TABLE merge_drafts (
  project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
  draft TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

-- What was only the default is no choice of the user.
UPDATE projects SET settings = json_remove(settings, '$.branches.pattern')
WHERE json_extract(settings, '$.branches.pattern') = '{type}/{name}';
UPDATE projects SET settings = json_remove(settings, '$.branches.finish')
WHERE json_extract(settings, '$.branches.finish') = 'merge';
UPDATE workspaces SET default_settings = json_remove(default_settings, '$.branches.pattern')
WHERE json_extract(default_settings, '$.branches.pattern') = '{type}/{name}';
UPDATE workspaces SET default_settings = json_remove(default_settings, '$.branches.finish')
WHERE json_extract(default_settings, '$.branches.finish') = 'merge';

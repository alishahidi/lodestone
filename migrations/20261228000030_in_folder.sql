-- Finished work of these comes into the user's own folder, not committed. Older plans collect commits on their branch.
ALTER TABLE milestones ADD COLUMN in_folder INTEGER NOT NULL DEFAULT 0;
-- Names the plan that a milestone belongs to. Several plans can work on one branch, and none waits for another.
ALTER TABLE milestones ADD COLUMN plan TEXT;

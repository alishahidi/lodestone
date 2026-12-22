-- When the plan was approved. Its milestones have the same time in created_at.
ALTER TABLE plan_drafts ADD COLUMN approved_at INTEGER;
-- The size the roadmap was written for: a plan for 3 to 8 tasks is no plan for a large request.
ALTER TABLE plan_drafts ADD COLUMN roadmap_size TEXT;
UPDATE plan_drafts SET roadmap_size = size WHERE roadmap_at IS NOT NULL;

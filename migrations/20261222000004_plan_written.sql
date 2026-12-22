-- When the writing of the plan's parts began. NULL until they are written for this request and these answers.
ALTER TABLE plan_drafts ADD COLUMN documents_at INTEGER;
ALTER TABLE plan_drafts ADD COLUMN roadmap_at INTEGER;

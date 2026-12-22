-- The questions asked before planning, with the user's answers, as JSON. NULL until they are asked.
ALTER TABLE plan_drafts ADD COLUMN questions TEXT;

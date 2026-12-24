-- What the user wrote besides the questions. Every run that plans is told it word for word.
ALTER TABLE plan_drafts ADD COLUMN notes TEXT NOT NULL DEFAULT '';
-- 1 when the user changed the tasks by hand: how many there may be is a rule for Claude Code only.
ALTER TABLE plan_drafts ADD COLUMN roadmap_own INTEGER NOT NULL DEFAULT 0;

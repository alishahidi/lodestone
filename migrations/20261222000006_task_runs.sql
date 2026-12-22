-- When the user said that the project's own commands may run on this computer.
ALTER TABLE projects ADD COLUMN trusted_at INTEGER;
-- The branch that collects the commits of the milestone's plan. One plan, one branch.
ALTER TABLE milestones ADD COLUMN branch TEXT NOT NULL DEFAULT 'lodestone/tasks';
UPDATE milestones SET branch = 'lodestone/plan-' || created_at;
-- What the verifier found about the run's work, as JSON.
ALTER TABLE runs ADD COLUMN report TEXT;

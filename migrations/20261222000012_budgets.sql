-- Limits count tokens, and share one set of thresholds (`budget_rules` in app_settings).
ALTER TABLE budgets DROP COLUMN limit_usd;
ALTER TABLE budgets DROP COLUMN warn_pct;
ALTER TABLE budgets DROP COLUMN pause_pct;
ALTER TABLE budgets DROP COLUMN stop_pct;
-- A limit for tasks belongs to a project now, and is the same for each of its tasks.
DELETE FROM budgets WHERE scope = 'task';
ALTER TABLE tasks DROP COLUMN token_budget;

-- What the runs of deleted projects used: it was spent all the same. No link to anything that is gone.
CREATE TABLE deleted_usage (
    at                 INTEGER NOT NULL,
    workspace_id       TEXT NOT NULL,
    model              TEXT NOT NULL,
    tokens             INTEGER NOT NULL,
    cache_read_tokens  INTEGER NOT NULL,
    cache_read_counted INTEGER NOT NULL,
    cost_usd           REAL NOT NULL
);
CREATE INDEX idx_deleted_usage_at ON deleted_usage(at);

-- What each run used, as budgets count it: the one place in SQL that weighs cache reads. The same
-- rule is in `Usage::weighted_tokens`. A run counts for the day it started.
CREATE VIEW run_usage AS
    SELECT r.started_at AS at, p.workspace_id, r.project_id, r.task_id, r.model,
        r.input_tokens + r.output_tokens + r.cache_write_tokens AS uncached_tokens,
        r.cache_read_tokens,
        CAST(ROUND(r.cache_read_tokens * COALESCE(json_extract(p.settings, '$.cache_read_weight'), 0.1)) AS INTEGER)
            AS cache_read_counted,
        r.cost_usd
    FROM runs r JOIN projects p ON p.id = r.project_id;

CREATE VIEW spent AS
    SELECT at, workspace_id, project_id, task_id, model, uncached_tokens + cache_read_counted AS tokens,
        cache_read_tokens, cache_read_counted, cost_usd
    FROM run_usage
    UNION ALL
    SELECT at, workspace_id, NULL, NULL, model, tokens, cache_read_tokens, cache_read_counted, cost_usd
    FROM deleted_usage;

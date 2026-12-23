-- Runs of Claude Code for a whole workspace and not for one of its projects, such as reading the Inbox.
CREATE TABLE workspace_runs (
    id                 TEXT PRIMARY KEY NOT NULL,
    workspace_id       TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    kind               TEXT NOT NULL,
    model              TEXT NOT NULL,
    started_at         INTEGER NOT NULL,
    ended_at           INTEGER,
    exit_status        TEXT NOT NULL DEFAULT 'running',
    input_tokens       INTEGER NOT NULL DEFAULT 0,
    output_tokens      INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cost_usd           REAL NOT NULL DEFAULT 0,
    log_path           TEXT,
    error              TEXT
);
CREATE INDEX idx_workspace_runs_workspace ON workspace_runs(workspace_id);
CREATE INDEX idx_workspace_runs_started_at ON workspace_runs(started_at);

-- They count for the day and for the workspace, like all others. `spent` reads this view.
DROP VIEW spent;
DROP VIEW run_usage;
CREATE VIEW run_usage AS
    SELECT r.started_at AS at, p.workspace_id, r.project_id, r.task_id, r.model,
        r.input_tokens + r.output_tokens + r.cache_write_tokens AS uncached_tokens,
        r.cache_read_tokens,
        CAST(ROUND(r.cache_read_tokens * COALESCE(json_extract(p.settings, '$.cache_read_weight'), 0.1)) AS INTEGER)
            AS cache_read_counted,
        r.cost_usd
    FROM runs r JOIN projects p ON p.id = r.project_id
    UNION ALL
    SELECT r.started_at, r.workspace_id, NULL, NULL, r.model,
        r.input_tokens + r.output_tokens + r.cache_write_tokens,
        r.cache_read_tokens,
        CAST(ROUND(r.cache_read_tokens * COALESCE(json_extract(w.default_settings, '$.cache_read_weight'), 0.1)) AS INTEGER),
        r.cost_usd
    FROM workspace_runs r JOIN workspaces w ON w.id = r.workspace_id;

CREATE VIEW spent AS
    SELECT at, workspace_id, project_id, task_id, model, uncached_tokens + cache_read_counted AS tokens,
        cache_read_tokens, cache_read_counted, cost_usd
    FROM run_usage
    UNION ALL
    SELECT at, workspace_id, NULL, NULL, model, tokens, cache_read_tokens, cache_read_counted, cost_usd
    FROM deleted_usage;

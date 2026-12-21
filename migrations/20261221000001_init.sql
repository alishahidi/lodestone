-- Lodestone initial schema.
-- Ids are ULID strings. Timestamps are Unix milliseconds.
-- List fields (tags, scope_paths, ...) are JSON arrays stored as TEXT.

CREATE TABLE workspaces (
    id               TEXT PRIMARY KEY NOT NULL,
    name             TEXT NOT NULL,
    description      TEXT NOT NULL DEFAULT '',
    default_settings TEXT NOT NULL DEFAULT '{}',
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);

CREATE TABLE projects (
    id           TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    root_path    TEXT NOT NULL,
    stack_hint   TEXT NOT NULL DEFAULT '',
    status       TEXT NOT NULL DEFAULT 'draft',
    settings     TEXT NOT NULL DEFAULT '{}',
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_projects_workspace ON projects(workspace_id);

CREATE TABLE documents (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    path       TEXT NOT NULL,
    version    INTEGER NOT NULL DEFAULT 1,
    approved   INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (project_id, path)
);
CREATE INDEX idx_documents_project ON documents(project_id);

-- One row per saved version of a document, for the Plan tab's history.
CREATE TABLE document_versions (
    id          TEXT PRIMARY KEY NOT NULL,
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    version     INTEGER NOT NULL,
    content     TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    UNIQUE (document_id, version)
);
CREATE INDEX idx_document_versions_document ON document_versions(document_id);

CREATE TABLE milestones (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    goal       TEXT NOT NULL DEFAULT '',
    "order"    INTEGER NOT NULL DEFAULT 0,
    status     TEXT NOT NULL DEFAULT 'todo',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_milestones_project ON milestones(project_id);

CREATE TABLE tasks (
    id                  TEXT PRIMARY KEY NOT NULL,
    project_id          TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    milestone_id        TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    title               TEXT NOT NULL,
    description         TEXT NOT NULL DEFAULT '',
    tags                TEXT NOT NULL DEFAULT '[]',
    size                TEXT NOT NULL DEFAULT 's',
    scope_paths         TEXT NOT NULL DEFAULT '[]',
    context_files       TEXT NOT NULL DEFAULT '[]',
    acceptance_criteria TEXT NOT NULL DEFAULT '[]',
    model               TEXT,
    token_estimate      INTEGER NOT NULL DEFAULT 0,
    token_budget        INTEGER NOT NULL DEFAULT 0,
    status              TEXT NOT NULL DEFAULT 'todo',
    attempts            INTEGER NOT NULL DEFAULT 0,
    summary             TEXT,
    "order"             INTEGER NOT NULL DEFAULT 0,
    commit_sha          TEXT,
    status_reason       TEXT,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE INDEX idx_tasks_project ON tasks(project_id);
CREATE INDEX idx_tasks_milestone ON tasks(milestone_id);
CREATE INDEX idx_tasks_project_status ON tasks(project_id, status);

CREATE TABLE task_dependencies (
    task_id       TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    depends_on_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, depends_on_id)
);
CREATE INDEX idx_task_dependencies_depends_on ON task_dependencies(depends_on_id);

CREATE TABLE runs (
    id                 TEXT PRIMARY KEY NOT NULL,
    project_id         TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    task_id            TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    kind               TEXT NOT NULL,
    model              TEXT NOT NULL,
    session_id         TEXT,
    started_at         INTEGER NOT NULL,
    ended_at           INTEGER,
    exit_status        TEXT NOT NULL DEFAULT 'running',
    input_tokens       INTEGER NOT NULL DEFAULT 0,
    output_tokens      INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cost_usd           REAL NOT NULL DEFAULT 0,
    log_path           TEXT,
    error              TEXT,
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
);
CREATE INDEX idx_runs_project ON runs(project_id);
CREATE INDEX idx_runs_task ON runs(task_id);
CREATE INDEX idx_runs_started_at ON runs(started_at);
CREATE INDEX idx_runs_exit_status ON runs(exit_status);

CREATE TABLE budgets (
    id           TEXT PRIMARY KEY NOT NULL,
    scope        TEXT NOT NULL,
    scope_id     TEXT,
    limit_tokens INTEGER NOT NULL,
    limit_usd    REAL,
    warn_pct     INTEGER NOT NULL DEFAULT 70,
    pause_pct    INTEGER NOT NULL DEFAULT 90,
    stop_pct     INTEGER NOT NULL DEFAULT 100,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
-- One budget per scope (scope_id is NULL for daily, so COALESCE it).
CREATE UNIQUE INDEX idx_budgets_scope ON budgets(scope, COALESCE(scope_id, ''));

CREATE TABLE decisions (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    task_id    TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    title      TEXT NOT NULL,
    rationale  TEXT NOT NULL DEFAULT '',
    created_by TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_decisions_project ON decisions(project_id);
CREATE INDEX idx_decisions_task ON decisions(task_id);

CREATE TABLE skills (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    tags        TEXT NOT NULL DEFAULT '[]',
    source      TEXT NOT NULL,
    source_ref  TEXT NOT NULL DEFAULT '',
    local_path  TEXT NOT NULL,
    version     TEXT NOT NULL DEFAULT '',
    enabled     INTEGER NOT NULL DEFAULT 1,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    UNIQUE (source, source_ref, name)
);

CREATE TABLE project_skills (
    id           TEXT PRIMARY KEY NOT NULL,
    project_id   TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    skill_id     TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    installed_at INTEGER NOT NULL,
    reason       TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    UNIQUE (project_id, skill_id)
);
CREATE INDEX idx_project_skills_project ON project_skills(project_id);
CREATE INDEX idx_project_skills_skill ON project_skills(skill_id);

-- Append-only activity log. Never updated or deleted by the app,
-- except through the ON DELETE cascades of its project.
CREATE TABLE events (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    task_id    TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    kind       TEXT NOT NULL,
    payload    TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_events_project_created ON events(project_id, created_at);
CREATE INDEX idx_events_task ON events(task_id);

-- Key/value app settings (theme, default models, claude path, ...).
CREATE TABLE app_settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

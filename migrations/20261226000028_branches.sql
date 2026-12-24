-- What Lodestone knows about a branch of a project besides what git says: where it started, and what the user wants with it.
CREATE TABLE project_branches (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    base       TEXT NOT NULL,
    finish     TEXT NOT NULL,
    -- The user made it. Lodestone never deletes such a one.
    is_users   INTEGER NOT NULL DEFAULT 0,
    pr_url     TEXT,
    pr_state   TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, name)
);

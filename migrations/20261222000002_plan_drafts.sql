-- The request a project is planning: one per project, replaced when another request is sized.
CREATE TABLE plan_drafts (
    project_id TEXT PRIMARY KEY NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    request    TEXT NOT NULL,
    answer     TEXT NOT NULL, -- how Claude Code sized it, as JSON
    size       TEXT NOT NULL, -- the size to plan for: the answer's, or the user's own choice
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

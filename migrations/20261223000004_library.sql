-- The library: what guides the agents of a workspace.
CREATE TABLE library_items (
    id           TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    -- The only project it is for. NULL for an item of the workspace.
    project_id   TEXT REFERENCES projects(id) ON DELETE CASCADE,
    -- The item that it replaces in its project. When that one is deleted, this one stays.
    overrides_id TEXT REFERENCES library_items(id) ON DELETE SET NULL,
    kind         TEXT NOT NULL,
    name         TEXT NOT NULL,
    -- The name of its file.
    slug         TEXT NOT NULL,
    enabled      INTEGER NOT NULL DEFAULT 1,
    -- Whether every project uses it. Otherwise library_item_projects says which ones do. When the last
    -- of those is deleted, no project uses it: it must not reach all of them then.
    everywhere   INTEGER NOT NULL DEFAULT 1,
    body         TEXT NOT NULL,
    version      INTEGER NOT NULL DEFAULT 1,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE UNIQUE INDEX idx_library_items_slug
    ON library_items(workspace_id, COALESCE(project_id, ''), kind, slug);
CREATE INDEX idx_library_items_project ON library_items(project_id);
CREATE UNIQUE INDEX idx_library_items_overrides ON library_items(overrides_id, project_id);

CREATE TABLE library_item_projects (
    item_id    TEXT NOT NULL REFERENCES library_items(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    PRIMARY KEY (item_id, project_id)
);
CREATE INDEX idx_library_item_projects_project ON library_item_projects(project_id);

-- One row for each version of an item, also the newest.
CREATE TABLE library_item_versions (
    item_id    TEXT NOT NULL REFERENCES library_items(id) ON DELETE CASCADE,
    version    INTEGER NOT NULL,
    name       TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (item_id, version)
);

-- Which source of instructions wins, the strongest first. NULL until the user changes it.
ALTER TABLE workspaces ADD COLUMN instruction_order TEXT;

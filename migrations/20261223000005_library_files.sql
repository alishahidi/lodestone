-- What Lodestone wrote into the files of a project from the library: only its own part of each file, never
-- what the user has there.
CREATE TABLE library_files (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path       TEXT NOT NULL,
    content    TEXT NOT NULL,
    PRIMARY KEY (project_id, path)
);

-- Each time the library was applied to a project, so that it can be undone. The files as they were before
-- are not here but in the project's folder: they can hold secrets.
CREATE TABLE library_applies (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    files      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    undone_at  INTEGER
);
CREATE INDEX idx_library_applies_project ON library_applies(project_id);

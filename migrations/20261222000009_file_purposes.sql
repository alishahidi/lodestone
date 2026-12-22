-- One line about what a file is for, made from the content with this id in git.
CREATE TABLE file_purposes (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path       TEXT NOT NULL,
    content_id TEXT NOT NULL,
    purpose    TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, path)
);

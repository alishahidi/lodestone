-- What a research task found out last. It becomes a document when it was reviewed, or when a person accepts it.
CREATE TABLE research_notes (
    task_id    TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    run_id     TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    text       TEXT NOT NULL,
    summary    TEXT NOT NULL,
    -- What the run opened and searched for, one line each. The review needs it.
    looked_at  TEXT NOT NULL,
    -- 1 until it is reviewed and refused, or the user said something new. Then it is only the start of the next one.
    waits      INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL
);

-- Which task a document of research comes from. The document stays when the task is deleted.
CREATE TABLE research_documents (
    document_id TEXT PRIMARY KEY NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    task_id     TEXT UNIQUE REFERENCES tasks(id) ON DELETE SET NULL
);

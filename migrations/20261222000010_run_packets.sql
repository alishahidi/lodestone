-- What a session was told. In a table of its own: it is long, and only looked at one at a time.
CREATE TABLE run_packets (
    run_id TEXT PRIMARY KEY NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    prompt TEXT NOT NULL,
    parts  TEXT NOT NULL
);

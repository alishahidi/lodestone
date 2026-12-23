-- What came of checking all projects of a change set together, as JSON. Only the last time counts.
CREATE TABLE change_checks (
    change_set_id TEXT PRIMARY KEY NOT NULL REFERENCES change_sets(id) ON DELETE CASCADE,
    report        TEXT NOT NULL
);

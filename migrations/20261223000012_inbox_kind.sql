-- What a drop is about: `dropped`, or `alignment` when it is the library itself.
ALTER TABLE inbox_drops ADD COLUMN kind TEXT NOT NULL DEFAULT 'dropped';

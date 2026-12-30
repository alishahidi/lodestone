-- A talk is several requests that follow each other. What is looked for is read out of the text by the database itself.
ALTER TABLE walks ADD COLUMN thread TEXT GENERATED ALWAYS AS (json_extract(walk, '$.thread')) VIRTUAL;
ALTER TABLE walks ADD COLUMN state TEXT GENERATED ALWAYS AS (json_extract(walk, '$.state')) VIRTUAL;
CREATE INDEX idx_walks_thread ON walks(thread);
CREATE INDEX idx_walks_state ON walks(state);

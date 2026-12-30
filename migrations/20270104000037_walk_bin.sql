-- A talk that was thrown away stays in the bin for a while. Until then nothing of it is lost.
ALTER TABLE walks ADD COLUMN binned_at INTEGER;
CREATE INDEX idx_walks_binned ON walks(binned_at) WHERE binned_at IS NOT NULL;

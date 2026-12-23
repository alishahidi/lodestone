-- The version that an item of the user had before a source took its place. It comes back when the source is
-- removed. NULL for an item that the source brought.
ALTER TABLE library_origins ADD COLUMN before_version INTEGER;

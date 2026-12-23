-- The newest events of all projects, for Home. Without it, all events are sorted each time.
CREATE INDEX idx_events_created ON events(created_at, id);

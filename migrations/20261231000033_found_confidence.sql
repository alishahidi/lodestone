-- How sure a link is that was found: 'high' when the files name the other project's thing itself, 'medium' when only names fit.
ALTER TABLE found_links ADD COLUMN confidence TEXT NOT NULL DEFAULT 'medium';

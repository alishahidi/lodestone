-- What the user decided about the work of one project: about which commit, so that it does not count for another one.
ALTER TABLE change_set_parts ADD COLUMN approved_commit TEXT;
ALTER TABLE change_set_parts ADD COLUMN rolled_back_commit TEXT;
-- What stood at the task before, for the way back.
ALTER TABLE change_set_parts ADD COLUMN rolled_back_reason TEXT;

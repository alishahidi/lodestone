---
name: database-migration
description: Use it when a database schema changes, or when existing rows must be changed. It keeps data and running programs safe.
tags: [db, database, migration]
---

# Change a schema without losing anything

1. Look at how this project does it: the tool, the names of the files, and the last two migrations. Write yours in the same way.
2. **Never change a migration that may have run.** Add a new one.
3. Ask of every statement:
   - Does it lose data? Dropping or narrowing a column does. Is that wanted, and is it said?
   - Does it work on a table that has rows? `NOT NULL` without a default does not.
   - Does it lock a large table? Adding an index or a check can. Use the way that does not lock, when the database has one.
   - Does the version of the program that still runs work with it?
4. A rename, or another type, takes several steps: add the new column, write both, copy the old rows, read the new one, and remove the
   old one in a later release. Do only the steps that the task asks for.
5. Copy rows in batches when there can be many. It must be safe to run again after it stopped half way.
6. Write the way back, when the project has such files. When there is no way back, say so in the migration.
7. Test it on a database that has rows from before, not only on an empty one. Then check the rows, not only that it ran.

Rules that must always hold belong into the database: unique, foreign key, not null, check. Give an index to what is searched by.

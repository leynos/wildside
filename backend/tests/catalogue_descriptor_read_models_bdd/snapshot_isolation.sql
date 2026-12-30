-- These views run inside the reader's transaction in a disposable database.
ALTER TABLE route_categories RENAME TO seeded_categories;
CREATE VIEW route_categories AS
SELECT * FROM seeded_categories
WHERE current_setting('transaction_isolation') = 'repeatable read';

ALTER TABLE tags RENAME TO seeded_tags;
CREATE VIEW tags AS
SELECT * FROM seeded_tags
WHERE current_setting('transaction_isolation') = 'repeatable read';

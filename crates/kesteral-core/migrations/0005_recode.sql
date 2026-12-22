-- Kesteral 0.2: history per person, recently deleted, saved searches, find doubles, better search.

-- Whose profile a change happened on. Kept after the person is gone, so their number is never reused.
ALTER TABLE activity ADD COLUMN person_id INTEGER;
-- The second person, for connections.
ALTER TABLE activity ADD COLUMN other_id INTEGER;
UPDATE activity SET person_id = target_id WHERE target_kind = 'person';
UPDATE activity SET person_id = (SELECT person_id FROM data_point WHERE id = target_id) WHERE target_kind = 'data_point';
UPDATE activity SET person_id = (SELECT person_id FROM note WHERE id = target_id) WHERE target_kind = 'note';
UPDATE activity SET (person_id, other_id) = (SELECT from_person_id, to_person_id FROM connection WHERE id = target_id)
    WHERE target_kind = 'connection';
CREATE INDEX activity_person ON activity(person_id);
CREATE INDEX activity_other ON activity(other_id) WHERE other_id IS NOT NULL;

-- Deleted things wait here as JSON until they're restored or 30 days pass.
CREATE TABLE trash (
    id         INTEGER PRIMARY KEY,
    at         INTEGER NOT NULL,
    kind       TEXT    NOT NULL,
    person_id  INTEGER NOT NULL,
    title      TEXT    NOT NULL,
    payload    TEXT    NOT NULL
);
CREATE INDEX trash_at ON trash(at DESC);
CREATE INDEX trash_person ON trash(person_id);
-- Files a deleted thing still needs, so their bytes aren't cleaned up yet.
CREATE TABLE trash_file (
    trash_id INTEGER NOT NULL REFERENCES trash(id) ON DELETE CASCADE,
    file_id  INTEGER NOT NULL REFERENCES file(id) ON DELETE CASCADE,
    PRIMARY KEY (trash_id, file_id)
) WITHOUT ROWID;
CREATE INDEX trash_file_file ON trash_file(file_id);

CREATE TABLE saved_search (
    id     INTEGER PRIMARY KEY,
    name   TEXT NOT NULL,
    query  TEXT NOT NULL UNIQUE
);

-- Pairs the user said are two different people. `a` is always the smaller id.
CREATE TABLE not_double (
    a INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    b INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    PRIMARY KEY (a, b)
) WITHOUT ROWID;

CREATE INDEX data_point_kind ON data_point(kind);
CREATE INDEX person_name ON person(name COLLATE NOCASE);

-- Detail search used to index raw JSON, so "city" matched everyone with a city, and saved passwords
-- were searchable. Index only the values, and never passwords.
DROP TRIGGER data_point_ai;
DROP TRIGGER data_point_ad;
DROP TRIGGER data_point_au;
DROP TABLE data_point_fts;
-- One damaged row must not stop the whole update, so it simply isn't searchable by these parts.
ALTER TABLE data_point ADD COLUMN parts TEXT GENERATED ALWAYS AS (CASE WHEN json_valid(extra) THEN concat_ws(' ',
    json_extract(extra, '$.city'), json_extract(extra, '$.state'), json_extract(extra, '$.country'),
    json_extract(extra, '$.coords'), json_extract(extra, '$.user_id'), json_extract(extra, '$.display_name'),
    json_extract(extra, '$.url'), json_extract(extra, '$.login')) END) VIRTUAL;
CREATE VIRTUAL TABLE data_point_fts USING fts5(
    label, value, source, parts, content='data_point', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER data_point_ai AFTER INSERT ON data_point BEGIN
    INSERT INTO data_point_fts(rowid, label, value, source, parts)
        VALUES (new.id, new.label, new.value, new.source, new.parts);
END;
CREATE TRIGGER data_point_ad AFTER DELETE ON data_point BEGIN
    INSERT INTO data_point_fts(data_point_fts, rowid, label, value, source, parts)
        VALUES ('delete', old.id, old.label, old.value, old.source, old.parts);
END;
CREATE TRIGGER data_point_au AFTER UPDATE OF label, value, source, extra ON data_point BEGIN
    INSERT INTO data_point_fts(data_point_fts, rowid, label, value, source, parts)
        VALUES ('delete', old.id, old.label, old.value, old.source, old.parts);
    INSERT INTO data_point_fts(rowid, label, value, source, parts)
        VALUES (new.id, new.label, new.value, new.source, new.parts);
END;
INSERT INTO data_point_fts(data_point_fts) VALUES ('rebuild');

-- Files can be found by name.
CREATE VIRTUAL TABLE file_fts USING fts5(
    original_name, content='file', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER file_ai AFTER INSERT ON file BEGIN
    INSERT INTO file_fts(rowid, original_name) VALUES (new.id, new.original_name);
END;
CREATE TRIGGER file_ad AFTER DELETE ON file BEGIN
    INSERT INTO file_fts(file_fts, rowid, original_name) VALUES ('delete', old.id, old.original_name);
END;
CREATE TRIGGER file_au AFTER UPDATE OF original_name ON file BEGIN
    INSERT INTO file_fts(file_fts, rowid, original_name) VALUES ('delete', old.id, old.original_name);
    INSERT INTO file_fts(rowid, original_name) VALUES (new.id, new.original_name);
END;
INSERT INTO file_fts(file_fts) VALUES ('rebuild');

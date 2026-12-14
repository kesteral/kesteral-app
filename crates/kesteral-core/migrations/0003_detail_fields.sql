-- Details get structured extra fields (location parts, coordinates, account IDs and logins).
-- Kinds are now checked in code, so adding a kind never needs a table rebuild again.

DROP TRIGGER data_point_ai;
DROP TRIGGER data_point_ad;
DROP TRIGGER data_point_au;
DROP TABLE data_point_fts;

CREATE TABLE data_point_new (
    id          INTEGER PRIMARY KEY,
    person_id   INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL,
    label       TEXT,
    value       TEXT    NOT NULL,
    extra       TEXT    NOT NULL DEFAULT '{}',
    source      TEXT,
    found_on    TEXT,
    confidence  TEXT    NOT NULL DEFAULT 'unverified' CHECK (confidence IN ('unverified','likely','confirmed')),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
INSERT INTO data_point_new (id, person_id, kind, label, value, source, found_on, confidence, created_at, updated_at)
    SELECT id, person_id, kind, label, value, source, found_on, confidence, created_at, updated_at FROM data_point;
DROP TABLE data_point;
ALTER TABLE data_point_new RENAME TO data_point;

CREATE INDEX data_point_person ON data_point(person_id);
CREATE INDEX data_point_unverified ON data_point(updated_at DESC) WHERE confidence = 'unverified';

CREATE VIRTUAL TABLE data_point_fts USING fts5(
    label, value, source, extra, content='data_point', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER data_point_ai AFTER INSERT ON data_point BEGIN
    INSERT INTO data_point_fts(rowid, label, value, source, extra) VALUES (new.id, new.label, new.value, new.source, new.extra);
END;
CREATE TRIGGER data_point_ad AFTER DELETE ON data_point BEGIN
    INSERT INTO data_point_fts(data_point_fts, rowid, label, value, source, extra)
        VALUES ('delete', old.id, old.label, old.value, old.source, old.extra);
END;
CREATE TRIGGER data_point_au AFTER UPDATE OF label, value, source, extra ON data_point BEGIN
    INSERT INTO data_point_fts(data_point_fts, rowid, label, value, source, extra)
        VALUES ('delete', old.id, old.label, old.value, old.source, old.extra);
    INSERT INTO data_point_fts(rowid, label, value, source, extra) VALUES (new.id, new.label, new.value, new.source, new.extra);
END;
INSERT INTO data_point_fts(data_point_fts) VALUES ('rebuild');

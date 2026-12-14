-- Timestamps are Unix milliseconds. Confidence: unverified | likely | confirmed.

CREATE TABLE person (
    id          INTEGER PRIMARY KEY,
    name        TEXT    NOT NULL,
    aka         TEXT,
    summary     TEXT    NOT NULL DEFAULT '',
    is_empty    INTEGER NOT NULL DEFAULT 0,
    pinned      INTEGER NOT NULL DEFAULT 0,
    avatar_sha  TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX person_pinned ON person(pinned) WHERE pinned = 1;
CREATE INDEX person_updated ON person(updated_at DESC);

CREATE TABLE tag (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE person_tag (
    person_id INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    tag_id    INTEGER NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
    PRIMARY KEY (person_id, tag_id)
) WITHOUT ROWID;

CREATE TABLE data_point (
    id          INTEGER PRIMARY KEY,
    person_id   INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL CHECK (kind IN ('email','phone','username','address','ip','domain',
                                                 'wallet','plate','id_number','custom','account','event')),
    label       TEXT,
    value       TEXT    NOT NULL,
    source      TEXT,
    found_on    TEXT,
    confidence  TEXT    NOT NULL DEFAULT 'unverified' CHECK (confidence IN ('unverified','likely','confirmed')),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX data_point_person ON data_point(person_id);
CREATE INDEX data_point_unverified ON data_point(updated_at DESC) WHERE confidence = 'unverified';

CREATE TABLE file (
    id            INTEGER PRIMARY KEY,
    sha256        TEXT    NOT NULL UNIQUE,
    size          INTEGER NOT NULL,
    mime          TEXT    NOT NULL,
    original_name TEXT    NOT NULL,
    created_at    INTEGER NOT NULL
);

CREATE TABLE person_file (
    person_id   INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    file_id     INTEGER NOT NULL REFERENCES file(id) ON DELETE CASCADE,
    source      TEXT,
    found_on    TEXT,
    confidence  TEXT    NOT NULL DEFAULT 'unverified' CHECK (confidence IN ('unverified','likely','confirmed')),
    added_at    INTEGER NOT NULL,
    PRIMARY KEY (person_id, file_id)
) WITHOUT ROWID;
CREATE INDEX person_file_file ON person_file(file_id);

CREATE TABLE connection (
    id              INTEGER PRIMARY KEY,
    from_person_id  INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    to_person_id    INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    relation        TEXT    NOT NULL DEFAULT '',
    strength        INTEGER NOT NULL DEFAULT 3 CHECK (strength BETWEEN 1 AND 5),
    two_way         INTEGER NOT NULL DEFAULT 1,
    note            TEXT    NOT NULL DEFAULT '',
    source          TEXT,
    found_on        TEXT,
    confidence      TEXT    NOT NULL DEFAULT 'unverified' CHECK (confidence IN ('unverified','likely','confirmed')),
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL,
    CHECK (from_person_id <> to_person_id)
);
CREATE INDEX connection_from ON connection(from_person_id);
CREATE INDEX connection_to ON connection(to_person_id);

CREATE TABLE project (
    id          INTEGER PRIMARY KEY,
    name        TEXT    NOT NULL,
    description TEXT    NOT NULL DEFAULT '',
    status      TEXT    NOT NULL DEFAULT 'open' CHECK (status IN ('open','paused','closed')),
    priority    INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 4),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE project_person (
    project_id INTEGER NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    person_id  INTEGER NOT NULL REFERENCES person(id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, person_id)
) WITHOUT ROWID;

CREATE TABLE project_file (
    project_id INTEGER NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    file_id    INTEGER NOT NULL REFERENCES file(id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, file_id)
) WITHOUT ROWID;

CREATE TABLE note (
    id          INTEGER PRIMARY KEY,
    person_id   INTEGER REFERENCES person(id) ON DELETE CASCADE,
    project_id  INTEGER REFERENCES project(id) ON DELETE CASCADE,
    body        TEXT    NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX note_person ON note(person_id);
CREATE INDEX note_project ON note(project_id);

-- Change log; also feeds "Recent activity" and History.
CREATE TABLE activity (
    id           INTEGER PRIMARY KEY,
    at           INTEGER NOT NULL,
    action       TEXT    NOT NULL,
    target_kind  TEXT    NOT NULL,
    target_id    INTEGER,
    summary      TEXT    NOT NULL
);
CREATE INDEX activity_at ON activity(at DESC);
CREATE INDEX activity_target ON activity(target_kind, target_id);

-- Full-text search.
CREATE VIRTUAL TABLE person_fts USING fts5(
    name, aka, summary, content='person', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER person_ai AFTER INSERT ON person BEGIN
    INSERT INTO person_fts(rowid, name, aka, summary) VALUES (new.id, new.name, new.aka, new.summary);
END;
CREATE TRIGGER person_ad AFTER DELETE ON person BEGIN
    INSERT INTO person_fts(person_fts, rowid, name, aka, summary) VALUES ('delete', old.id, old.name, old.aka, old.summary);
END;
CREATE TRIGGER person_au AFTER UPDATE OF name, aka, summary ON person BEGIN
    INSERT INTO person_fts(person_fts, rowid, name, aka, summary) VALUES ('delete', old.id, old.name, old.aka, old.summary);
    INSERT INTO person_fts(rowid, name, aka, summary) VALUES (new.id, new.name, new.aka, new.summary);
END;

CREATE VIRTUAL TABLE data_point_fts USING fts5(
    label, value, source, content='data_point', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER data_point_ai AFTER INSERT ON data_point BEGIN
    INSERT INTO data_point_fts(rowid, label, value, source) VALUES (new.id, new.label, new.value, new.source);
END;
CREATE TRIGGER data_point_ad AFTER DELETE ON data_point BEGIN
    INSERT INTO data_point_fts(data_point_fts, rowid, label, value, source) VALUES ('delete', old.id, old.label, old.value, old.source);
END;
CREATE TRIGGER data_point_au AFTER UPDATE OF label, value, source ON data_point BEGIN
    INSERT INTO data_point_fts(data_point_fts, rowid, label, value, source) VALUES ('delete', old.id, old.label, old.value, old.source);
    INSERT INTO data_point_fts(rowid, label, value, source) VALUES (new.id, new.label, new.value, new.source);
END;

CREATE VIRTUAL TABLE note_fts USING fts5(
    body, content='note', content_rowid='id', tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER note_ai AFTER INSERT ON note BEGIN
    INSERT INTO note_fts(rowid, body) VALUES (new.id, new.body);
END;
CREATE TRIGGER note_ad AFTER DELETE ON note BEGIN
    INSERT INTO note_fts(note_fts, rowid, body) VALUES ('delete', old.id, old.body);
END;
CREATE TRIGGER note_au AFTER UPDATE OF body ON note BEGIN
    INSERT INTO note_fts(note_fts, rowid, body) VALUES ('delete', old.id, old.body);
    INSERT INTO note_fts(rowid, body) VALUES (new.id, new.body);
END;

-- Milestone 2: image size and camera details for files.

ALTER TABLE file ADD COLUMN width  INTEGER;
ALTER TABLE file ADD COLUMN height INTEGER;
-- JSON array of [label, value] pairs read from the photo (camera, date taken, GPS...).
ALTER TABLE file ADD COLUMN exif   TEXT NOT NULL DEFAULT '[]';

CREATE INDEX file_created ON file(created_at DESC);
CREATE INDEX person_tag_tag ON person_tag(tag_id);

-- Files marked as voice messages get their own tab on the profile.
ALTER TABLE person_file ADD COLUMN voice INTEGER NOT NULL DEFAULT 0;

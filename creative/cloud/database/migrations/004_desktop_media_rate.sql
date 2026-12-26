CREATE TABLE IF NOT EXISTS desktop_media_rate (
    key text PRIMARY KEY,
    started timestamptz NOT NULL,
    count bigint NOT NULL
);

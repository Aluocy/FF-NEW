CREATE TABLE reference_cards (
    id text PRIMARY KEY,
    series_id text NOT NULL REFERENCES series(id) ON DELETE CASCADE,
    revision bigint NOT NULL DEFAULT 1,
    data jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX reference_cards_series ON reference_cards(series_id, created_at);

-- Dominant pigment color extraction for "Search by Pigment" discovery.
ALTER TABLE objects
    ADD COLUMN IF NOT EXISTS dominant_hex TEXT,
    ADD COLUMN IF NOT EXISTS color_family TEXT;

CREATE INDEX IF NOT EXISTS idx_objects_color_family
    ON objects (color_family, quality_score DESC)
    WHERE NOT is_archived AND color_family IS NOT NULL;

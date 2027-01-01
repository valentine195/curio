-- Rebalance quality_score (0–100) without the 3D model bonus so 2D and 3D works
-- compete equally on visual and metadata completeness.
UPDATE objects o
SET quality_score = (
    (CASE WHEN o.has_primary_image THEN 45 ELSE 0 END)
    + (CASE WHEN btrim(o.title) <> '' AND o.title <> 'Untitled Object' AND o.title <> o.external_id THEN 15 ELSE 0 END)
    + (CASE WHEN o.summary IS NOT NULL AND length(btrim(o.summary)) > 40 THEN 15 ELSE 0 END)
    + (CASE WHEN o.year_start IS NOT NULL THEN 15 ELSE 0 END)
    + (CASE WHEN EXISTS (SELECT 1 FROM object_makers m WHERE m.object_id = o.id) THEN 10 ELSE 0 END)
)::SMALLINT;

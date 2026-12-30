-- Add Cleveland Museum of Art (CMA) Open Access source
INSERT INTO sources (id, display_name, base_url, allowed_media_hosts, rate_limit_rps, enabled, config)
VALUES (
    'cma',
    'Cleveland Museum of Art',
    'https://www.clevelandart.org',
    ARRAY['openaccess-cdn.clevelandart.org', 'cdn.clevelandart.org'],
    3.0,
    true,
    '{"api_url": "https://openaccess-api.clevelandart.org/api/artworks/"}'::jsonb
)
ON CONFLICT (id) DO UPDATE SET
    display_name = EXCLUDED.display_name,
    base_url = EXCLUDED.base_url,
    allowed_media_hosts = EXCLUDED.allowed_media_hosts,
    rate_limit_rps = EXCLUDED.rate_limit_rps,
    config = EXCLUDED.config;

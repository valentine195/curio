-- Add The Metropolitan Museum of Art (Met) and Smithsonian National Museum of American History (NMAH)
INSERT INTO sources (id, display_name, base_url, allowed_media_hosts, rate_limit_rps, enabled, config)
VALUES
    (
        'met',
        'The Metropolitan Museum of Art',
        'https://www.metmuseum.org',
        ARRAY['images.metmuseum.org', 'collectionapi.metmuseum.org'],
        8.0,
        true,
        '{"api_url": "https://collectionapi.metmuseum.org/public/collection/v1/"}'::jsonb
    ),
    (
        'nmah',
        'National Museum of American History',
        'https://americanhistory.si.edu',
        ARRAY['ids.si.edu', '3d-api.si.edu', '3d.si.edu', 'americanhistory.si.edu', 'collections.si.edu'],
        5.0,
        true,
        '{"index_url": "https://smithsonian-open-access.s3-us-west-2.amazonaws.com/metadata/edan/nmah/index.txt"}'::jsonb
    )
ON CONFLICT (id) DO UPDATE SET
    display_name = EXCLUDED.display_name,
    base_url = EXCLUDED.base_url,
    allowed_media_hosts = EXCLUDED.allowed_media_hosts,
    rate_limit_rps = EXCLUDED.rate_limit_rps,
    config = EXCLUDED.config;

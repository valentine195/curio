-- Add Minneapolis Institute of Art (Mia), Cooper Hewitt (CHNDM), and Smithsonian National Museum of Natural History (NMNH)
INSERT INTO sources (id, display_name, base_url, allowed_media_hosts, rate_limit_rps, enabled, config)
VALUES
    (
        'mia',
        'Minneapolis Institute of Art',
        'https://collections.artsmia.org',
        ARRAY['1.api.artsmia.org', '2.api.artsmia.org', '3.api.artsmia.org', '4.api.artsmia.org', '5.api.artsmia.org', '6.api.artsmia.org', '7.api.artsmia.org', 'api.artsmia.org', 'cdn.dx.artsmia.org'],
        4.0,
        true,
        '{"api_url": "https://search.artsmia.org/image:valid"}'::jsonb
    ),
    (
        'chndm',
        'Cooper Hewitt, Smithsonian Design Museum',
        'https://collection.cooperhewitt.org',
        ARRAY['ids.si.edu', '3d-api.si.edu', '3d.si.edu', 'collection.cooperhewitt.org', 'images.collection.cooperhewitt.org', 'collections.si.edu'],
        5.0,
        true,
        '{"index_url": "https://smithsonian-open-access.s3-us-west-2.amazonaws.com/metadata/edan/chndm/index.txt"}'::jsonb
    ),
    (
        'nmnh',
        'National Museum of Natural History',
        'https://naturalhistory.si.edu',
        ARRAY['ids.si.edu', '3d-api.si.edu', '3d.si.edu', 'collections.nmnh.si.edu', 'collections.si.edu', 'naturalhistory.si.edu'],
        5.0,
        true,
        '{"units": ["nmnhminsci", "nmnhpaleo"]}'::jsonb
    )
ON CONFLICT (id) DO UPDATE SET
    display_name = EXCLUDED.display_name,
    base_url = EXCLUDED.base_url,
    allowed_media_hosts = EXCLUDED.allowed_media_hosts,
    rate_limit_rps = EXCLUDED.rate_limit_rps,
    config = EXCLUDED.config;

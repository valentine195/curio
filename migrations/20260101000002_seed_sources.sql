-- Seed initial museum sources with strict SSRF media host allowlists
INSERT INTO sources (id, display_name, base_url, allowed_media_hosts, rate_limit_rps, enabled, config)
VALUES
    (
        'nasm',
        'National Air and Space Museum',
        'https://airandspace.si.edu',
        ARRAY['ids.si.edu', '3d.si.edu', '3d-api.si.edu'],
        5.0,
        true,
        '{"s3_index_url": "https://smithsonian-open-access.s3-us-west-2.amazonaws.com/metadata/edan/nasm/index.txt"}'::jsonb
    ),
    (
        'smg',
        'Science Museum Group',
        'https://collection.sciencemuseumgroup.org.uk',
        ARRAY['coimages.sciencemuseumgroup.org.uk', 'smgco-images.s3.amazonaws.com'],
        2.0,
        true,
        '{"api_url": "https://collection.sciencemuseumgroup.org.uk/search/objects"}'::jsonb
    ),
    (
        'va',
        'Victoria & Albert Museum',
        'https://collections.vam.ac.uk',
        ARRAY['framemark.vam.ac.uk', 'iiif.vam.ac.uk'],
        2.0,
        true,
        '{"api_url": "https://api.vam.ac.uk/v2/objects/search"}'::jsonb
    ),
    (
        'aic',
        'Art Institute of Chicago',
        'https://www.artic.edu',
        ARRAY['www.artic.edu', 'lakeimagesweb.artic.edu'],
        2.0,
        true,
        '{"api_url": "https://api.artic.edu/api/v1/artworks", "iiif_url": "https://www.artic.edu/iiif/2"}'::jsonb
    )
ON CONFLICT (id) DO UPDATE SET
    display_name = EXCLUDED.display_name,
    base_url = EXCLUDED.base_url,
    allowed_media_hosts = EXCLUDED.allowed_media_hosts,
    rate_limit_rps = EXCLUDED.rate_limit_rps,
    config = EXCLUDED.config;

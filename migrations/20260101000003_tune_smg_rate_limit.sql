-- Lower SMG rate limit to 0.5 rps to avoid CloudFront/API 429 throttling on sustained backfills
UPDATE sources SET rate_limit_rps = 0.5 WHERE id = 'smg';

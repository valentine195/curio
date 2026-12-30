-- Slow Met API rate limit to 1.0 rps sequential to respect Imperva/WAF limits
UPDATE sources
SET rate_limit_rps = 1.0
WHERE id = 'met';

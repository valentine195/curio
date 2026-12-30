# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Primary visitors are curious browsers and researchers exploring historical, scientific, and artistic museum artifacts — either browsing serendipitously or looking up specific objects, makers, eras, and provenance for reference.

## Product Purpose

Curio (`curio.javalent.com`) aggregates open museum collections into a single, fast, calm discovery interface. It removes the friction of navigating disparate, slow, or inconsistent museum websites so visitors can search, filter, inspect high-resolution imagery and 3D models, and cite original records from one place.

## Positioning

Serendipitous cross-museum discovery: one calm, fast search across the National Air and Space Museum (NASM), Art Institute of Chicago (AIC), Victoria & Albert Museum (V&A), and Science Museum Group (SMG) — backed by a lossless two-layer ingestion pipeline (`raw_objects` → canonical `objects`) and deterministic quality ranking that surfaces complete, visual artifacts rather than raw alphabetical dumps or broken records.

## Operating Context

- Public web application deployed on k3s (`curio-api`, `curio-worker`, `curio-web`, PostgreSQL 16) at `curio.javalent.com`.
- Visitors arrive via direct browsing, search queries, shared filter URLs (`/collections?...`), or legacy Smithsonian EDAN item links (`/collections/<edan-id>`).
- Read-only public discovery in v1: no user accounts, login walls, or personal tracking.

## Capabilities and Constraints

- **v1 Sources:** NASM (Smithsonian Open Access S3 NDJSON + IDS images + 3D Voyager models), AIC (REST + IIIF 2.0), V&A (Collections API v2 + IIIF + AAT tags), and SMG (JSON:API + CDN images).
- **Discovery & Search:** Full-text weighted search, `pg_trgm` autocomplete (`/api/v1/suggest`), faceted filtering (museum, object type, license, public domain, 3D model, signed BCE/CE year range, maker, tag), URL-synced filter state, and daily-seeded deterministic `discovery` ranking.
- **Media:** Bounded on-demand SSRF-safe media proxy (`/media/{media_id}?w=400|800|1600&fmt=webp|jpeg`) with singleflight coalescing and bounded disk LRU cache; no bulk image mirroring.
- **Detail & Attribution:** Multi-image gallery with high-resolution zoom, embedded Smithsonian Voyager 3D viewer when available, cleaned/deduplicated metadata, one-click attribution copy, and direct link to the authoritative museum record.
- **Legacy Compatibility:** Preserve legacy `curio.javalent.com/collections/<edan-id>` URLs via canonical UUID redirect.
- **Future Roadmap (v2+):** Expect to add additional museum connectors and vector/similarity search (`pgvector`) in a future phase; keep architecture and UX extensible for more institutions and similarity-based exploration.

## Brand Commitments

- **Name:** Curio (`curio.javalent.com`).
- **Voice:** Quiet, curatorial, factual — let the museum artifacts and authoritative provenance speak without marketing hype.

## Evidence on Hand

- 60 committed golden JSON fixtures across all four museums under `tests/fixtures/` (`nasm`, `aic`, `va`, `smg`).
- Live PostgreSQL 16 development database seeded with 4,000 real objects (1,000 per museum), including BCE artifacts, public-domain works, restricted works, and NASM 3D Voyager models (`Bell X-1`, `1903 Wright Flyer`, `Space Shuttle Discovery`, `Apollo 11 Command Module`).
- Operational telemetry endpoint (`/api/v1/status/ingestion`) and status dashboard (`/status`).
- No user testimonials, press quotes, or pricing tiers exist; never fabricate them.

## Product Principles

1. **Artifacts lead, chrome recedes:** Every screen exists to put museum objects, imagery, 3D models, and provenance front and center.
2. **Honest provenance and rights:** Always surface the holding museum, license/public-domain status, and a direct link back to the authoritative source record.
3. **Calm, zero-friction discovery:** Fast faceted filtering, URL-shareable views, and deterministic quality ranking eliminate dead ends, blank titles, and broken thumbnails.
4. **Built to grow:** Information architecture and data contracts must scale cleanly as new museums and future similarity/vector discovery are added.

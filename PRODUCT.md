# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Primary visitors are curious browsers and researchers exploring historical, scientific, and artistic museum artifacts — either browsing serendipitously or looking up specific objects, makers, eras, and provenance for reference. Returning visitors can optionally sign in to curate personal collections, revisit viewing history, and get semantic recommendations.

## Product Purpose

Curio (`curio.javalent.com`) aggregates open museum collections into a single, fast, calm discovery interface. It removes the friction of navigating disparate, slow, or inconsistent museum websites so visitors can search, filter, inspect high-resolution imagery and 3D models, save collections, and cite original records from one place.

## Positioning

Serendipitous cross-museum discovery: one calm, fast search across ten institutions — National Air and Space Museum (NASM), National Museum of American History (NMAH), Cooper Hewitt Smithsonian Design Museum (CHNDM), Smithsonian National Museum of Natural History (NMNH), The Metropolitan Museum of Art (The Met), Minneapolis Institute of Art (Mia), Art Institute of Chicago (AIC), Cleveland Museum of Art (CMA), Victoria & Albert Museum (V&A), and Science Museum Group (SMG) — backed by a lossless two-layer ingestion pipeline (`raw_objects` → canonical `objects`), local ONNX semantic embeddings (`BAAI/bge-small-en-v1.5`), and deterministic quality ranking that surfaces complete, visual artifacts rather than raw alphabetical dumps or broken records.

## Operating Context

- Public web application deployed on k3s (`curio-api`, `curio-worker`, `curio-web`, PostgreSQL 16 + `pgvector`) at `curio.javalent.com`.
- Visitors arrive via direct browsing, search queries, shared filter URLs (`/collections?...`), shared curated collections (`/c/:slug`), or legacy Smithsonian EDAN item links (`/collections/<edan-id>`).
- Open public discovery with optional passwordless accounts (Google/Apple OAuth and WebAuthn Passkeys) for saved collections (`/saved`), viewing history, and personalized recommendations — never gated behind a login wall.

## Capabilities and Constraints

- **Sources (10 institutions):** NASM, NMAH, CHNDM, NMNH (Smithsonian Open Access S3 NDJSON + IDS images + 3D Voyager models), The Met (Collection API), Mia (Search API + CDN images + Sketchfab 3D models), AIC (REST + IIIF 2.0), CMA (Open Access API), V&A (Collections API v2 + IIIF + AAT tags), and SMG (JSON:API + CDN images).
- **Discovery & Hybrid Search:** Full-text weighted search, word-level `pg_trgm` fuzzy matching & autocomplete (`/api/v1/suggest`), hybrid semantic search & similar-object recommendations via `pgvector` (384-dim `BAAI/bge-small-en-v1.5` local ONNX embeddings), faceted filtering (museum, object type, license, public domain, 3D model, signed BCE/CE year range, maker, tag), URL-synced filter state, and daily-seeded deterministic `discovery` ranking.
- **Media:** Bounded on-demand SSRF-safe media proxy (`/media/{media_id}?w=400|800|1600&fmt=webp|jpeg`) with singleflight coalescing and bounded disk LRU cache; no bulk image mirroring.
- **Detail, Attribution & 3D:** Multi-image touch-swipe gallery with high-resolution zoom modal, embedded Smithsonian Voyager & Sketchfab 3D viewers when available, cleaned/deduplicated metadata, one-click attribution copy, dedicated `/attribution` rights & institution directory, OpenGraph previews, and direct links to authoritative museum records.
- **Optional Accounts & Collections:** Google/Apple OAuth and WebAuthn Passkeys (`/signin`), personal saved collections (`/saved`), public shareable collection links (`/c/:slug`), viewing history, and personalized recommendations.
- **Legacy Compatibility:** Preserve legacy `curio.javalent.com/collections/<edan-id>` URLs via canonical UUID redirect.

## Brand Commitments

- **Name:** Curio (`curio.javalent.com`).
- **Voice:** Quiet, curatorial, factual — let the museum artifacts and authoritative provenance speak without marketing hype.

## Evidence on Hand

- 150 committed golden JSON fixtures (15 per museum across all 10 sources) under `tests/fixtures/` with `insta` snapshot tests.
- Live PostgreSQL 16 + `pgvector` database with ~20,000+ ingested museum objects across all 10 institutions, including BCE artifacts, public-domain works, restricted works, and 3D models (Smithsonian Voyager & Mia Sketchfab).
- Operational telemetry endpoint (`/api/v1/status/ingestion`) and status dashboard (`/status`).
- No user testimonials, press quotes, or pricing tiers exist; never fabricate them.

## Product Principles

1. **Artifacts lead, chrome recedes:** Every screen exists to put museum objects, imagery, 3D models, and provenance front and center.
2. **Honest provenance and rights:** Always surface the holding museum, license/public-domain status, and a direct link back to the authoritative source record.
3. **Calm, zero-friction discovery:** Fast faceted filtering, URL-shareable views, and deterministic quality ranking eliminate dead ends, blank titles, and broken thumbnails.
4. **Built to grow:** Information architecture and data contracts scale cleanly as new museums and semantic discovery features are added.

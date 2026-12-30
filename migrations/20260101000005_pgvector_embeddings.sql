-- Enable pgvector and add 256-dim cosine similarity embeddings to objects
CREATE EXTENSION IF NOT EXISTS vector;

ALTER TABLE objects
    ADD COLUMN IF NOT EXISTS embedding vector(256),
    ADD COLUMN IF NOT EXISTS embedding_updated_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS idx_objects_embedding_hnsw
    ON objects USING hnsw (embedding vector_cosine_ops);

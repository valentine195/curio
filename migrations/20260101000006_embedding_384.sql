-- Upgrade pgvector embeddings from 256-dim feature hashes to 384-dim BGE-small-en-v1.5 embeddings
DROP INDEX IF EXISTS idx_objects_embedding_hnsw;

UPDATE objects
SET embedding = NULL,
    embedding_updated_at = NULL;

ALTER TABLE objects
    ALTER COLUMN embedding TYPE vector(384);

CREATE INDEX idx_objects_embedding_hnsw
    ON objects USING hnsw (embedding vector_cosine_ops);

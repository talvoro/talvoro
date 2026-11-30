-- The pgvector extension backs embedding storage in later epics. Enabling it first keeps every
-- later migration free to declare `vector` columns.
CREATE EXTENSION IF NOT EXISTS vector;

-- Shared, provider-canonical stack; source-specific Macro IDs are resolved on read.
SET LOCAL lock_timeout = '5s';
ALTER TABLE github_pull_request ADD COLUMN code_review_stack JSONB;

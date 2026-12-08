-- Per-attempt diagnostics: the tier the provider served the call at and why
-- it missed the prompt cache. Nullable and written once with the
-- finalization; never read by admission, pricing or settlement. Adding
-- nullable columns without defaults rewrites nothing.
SET LOCAL lock_timeout = '3s';

ALTER TABLE ai_usage_observation
    ADD COLUMN service_tier text,
    ADD COLUMN prompt_cache_outcome text,
    ADD COLUMN prompt_cache_provider_reason text,
    ADD COLUMN prompt_cache_derived_reason text,
    ADD COLUMN prompt_cache_changed_section text;

COMMENT ON COLUMN ai_usage_observation.prompt_cache_provider_reason IS
    'The provider''s own cache miss diagnosis (OpenAI prompt_cache_diagnostics, Anthropic diagnostics.cache_miss_reason).';
COMMENT ON COLUMN ai_usage_observation.prompt_cache_derived_reason IS
    'What changed since the previous call of the same session, on a miss; unexplained means nothing the request controls changed.';

-- USD per million tokens for GPT-6.3 Astra and GPT-6.1 Terra, verified
-- 2026-12-14 on their model pages:
-- https://developers.openai.com/api/docs/models/gpt-6.3-astra
-- https://developers.openai.com/api/docs/models/gpt-6.1-terra
-- Speed keys are accounting identities only; providers receive the real model id.
-- :long applies per request above 272,000 inclusive prompt tokens (cache reads
-- and writes count): 2x input and cache rates, 1.5x output.
-- Cache writes use the 30-minute retention price.
-- :priority is OpenAI's Fast mode (service_tier "priority"), 2x Standard.
-- GPT-6.3 Astra has no Ultrafast tier, and Macro offers Terra at Standard only.
INSERT INTO ai_pricing (
    model, price_per_million_in, price_per_million_out,
    price_per_million_cache_read, price_per_million_cache_write
) VALUES
    ('gpt-6.3-astra', 8, 40, 0.40, 10),
    ('gpt-6.3-astra:long', 16, 60, 0.80, 20),
    ('gpt-6.3-astra:priority', 16, 80, 0.80, 20),
    ('gpt-6.3-astra:priority:long', 32, 120, 1.60, 40),
    ('gpt-6.1-terra', 1, 5, 0.05, 1.25),
    ('gpt-6.1-terra:long', 2, 7.5, 0.10, 2.50)
ON CONFLICT (model) DO NOTHING;

-- When a release rollout judged the downtime of an applied update's batch
-- within the channel's limit. Until then its rollout is not idle, so a pass
-- judges it even after its agent reported back or its online window ended.
-- Nullable without a default, so nothing is rewritten.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update ADD COLUMN downtime_judged_at TIMESTAMPTZ;

-- How long a service-only runtime update keeps the teammate unavailable:
-- the controller stamps the fence and the restart as the guest reports
-- them, and the agent's next online report stamps its return.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    ADD COLUMN from_version TEXT,
    ADD COLUMN fenced_at TIMESTAMPTZ,
    ADD COLUMN restarted_at TIMESTAMPTZ,
    ADD COLUMN back_online_at TIMESTAMPTZ;

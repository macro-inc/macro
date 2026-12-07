-- Image recognitions of agent teammates' CAPTCHA runs: CapSolver reads a
-- reCAPTCHA tile grid, a slider or rotate puzzle, or text, and the agent acts
-- on the page itself. A run counts its recognitions beside its solves; the
-- rows are the idempotency record (with the answer a repeated recognizeId
-- replays) and the per-agent concurrency cap.
-- Backward compatible: the new column has a constant default, so running code
-- that never names it is unaffected and no row is rewritten. Its check is
-- added NOT VALID: every existing row holds 0, and no scan runs under the lock.
-- The foreign keys lock "User" and agent_captcha_runs against writes until
-- the file ends.
SET LOCAL lock_timeout = '5s';
ALTER TABLE agent_captcha_runs
    ADD COLUMN recognitions_used INTEGER NOT NULL DEFAULT 0,
    ADD CONSTRAINT agent_captcha_runs_recognitions_used_non_negative
        CHECK (recognitions_used >= 0) NOT VALID;

CREATE TABLE agent_captcha_recognitions (
    recognize_id UUID PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES agent_captcha_runs(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE ON UPDATE CASCADE,
    -- recaptchaTiles, vision or imageToText, as on the wire.
    kind TEXT NOT NULL CHECK (kind IN ('recaptchaTiles', 'vision', 'imageToText')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at TIMESTAMPTZ,
    -- The answer a repeated recognizeId replays; set with finished_at.
    outcome JSONB,
    -- CapSolver's task id, once a task was created.
    task_id TEXT,
    CHECK ((finished_at IS NULL) = (outcome IS NULL))
);
-- The per-agent running count, and the cascade from a deleted user.
CREATE INDEX agent_captcha_recognitions_user_created
    ON agent_captcha_recognitions (user_id, created_at);
-- The cascade from a deleted run.
CREATE INDEX agent_captcha_recognitions_run ON agent_captcha_recognitions (run_id);

-- CapSolver recognition prices, USD per answered task (one provider credit):
-- https://docs.capsolver.com/en/pricing/ — reCAPTCHA classification $0.40/k,
-- VisionEngine $1.50/k, ImageToText $0.40/k. Preserve any rate already set.
INSERT INTO ai_pricing (model, price_per_million_in, price_per_million_out, price_per_provider_credit)
VALUES
    ('capsolver-recaptcha-classification', 0, 0, 0.0004),
    ('capsolver-vision-engine', 0, 0, 0.0015),
    ('capsolver-image-to-text', 0, 0, 0.0004)
ON CONFLICT (model) DO NOTHING;

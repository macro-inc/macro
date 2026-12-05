SET LOCAL lock_timeout = '5s';

-- A computer's lifecycle state and its queued effects name the computer's
-- daemon (macrod, or an agent's teammate guest daemon) rather than macrod:
-- `macrod_connected` and `macrod_misses` become `daemon_connected` and
-- `daemon_misses`, and the `restart_macrod` effect becomes `restart_daemon`.
-- One row per computer and per queued effect; both tables stay small. Safe to
-- run again (rewritten rows no longer match), which mends a row an old replica
-- saved under macrod's names during the deploy.

UPDATE hosted_runtime
SET state = (state - 'macrod_connected' - 'macrod_misses')
    || jsonb_build_object(
        'daemon_connected', COALESCE(state -> 'macrod_connected', 'false'::jsonb),
        'daemon_misses', COALESCE(state -> 'macrod_misses', '0'::jsonb)
    )
WHERE state ? 'macrod_connected' OR state ? 'macrod_misses';

UPDATE hosted_runtime_effect
SET effect = jsonb_set(effect, '{effect}', '"restart_daemon"')
WHERE effect ->> 'effect' = 'restart_macrod';

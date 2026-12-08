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

-- TEMPORARY, for the deploy: a replica of the previous release still writes
-- macrod's names until it stops. These triggers rewrite such a write as it
-- lands, the same way as the UPDATEs above, and fire only when an old name
-- is present. The migration MACRO-8113 tracks, the release after, drops both
-- triggers and the function.
CREATE FUNCTION hosted_runtime_daemon_names_compat() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME = 'hosted_runtime' THEN
        NEW.state := (NEW.state - 'macrod_connected' - 'macrod_misses')
            || jsonb_build_object(
                'daemon_connected', COALESCE(
                    NEW.state -> 'macrod_connected', NEW.state -> 'daemon_connected', 'false'::jsonb
                ),
                'daemon_misses', COALESCE(
                    NEW.state -> 'macrod_misses', NEW.state -> 'daemon_misses', '0'::jsonb
                )
            );
    ELSE
        NEW.effect := jsonb_set(NEW.effect, '{effect}', '"restart_daemon"');
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER hosted_runtime_daemon_names_compat
BEFORE INSERT OR UPDATE OF state ON hosted_runtime
FOR EACH ROW
WHEN (NEW.state ? 'macrod_connected' OR NEW.state ? 'macrod_misses')
EXECUTE FUNCTION hosted_runtime_daemon_names_compat();

CREATE TRIGGER hosted_runtime_effect_daemon_names_compat
BEFORE INSERT OR UPDATE OF effect ON hosted_runtime_effect
FOR EACH ROW
WHEN (NEW.effect ->> 'effect' = 'restart_macrod')
EXECUTE FUNCTION hosted_runtime_daemon_names_compat();

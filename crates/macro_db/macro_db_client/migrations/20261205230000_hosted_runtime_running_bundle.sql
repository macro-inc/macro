-- What a computer runs, by bundle: the source commit and digest an applied
-- install or update put there. `runtime_version` stays the release that
-- bundle was, when it was one. Both NULL: unknown (a new image, a failed
-- rollback, a lost outcome). A release with no bundle is read as unknown.
-- Nullable adds are metadata-only; wait for the lock no longer than this.
SET LOCAL lock_timeout = '3s';
SET LOCAL statement_timeout = '30s';

ALTER TABLE hosted_runtime
    ADD COLUMN runtime_bundle TEXT,
    ADD COLUMN runtime_digest TEXT;

-- TEMPORARY, for the deploy: a replica of the previous release writes
-- `runtime_version` (an applied update, a failed rollback, a forgotten lease)
-- or `image` without the bundle, which would leave the bundle of what ran
-- before standing. Such a write (the release or image changes, the bundle
-- does not) makes what the computer runs unknown, which the rollout answers
-- with one update. A later migration, once no replica of the previous
-- release runs, drops the trigger and the function.
CREATE FUNCTION hosted_runtime_running_bundle_compat() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.runtime_bundle := NULL;
    NEW.runtime_digest := NULL;
    RETURN NEW;
END;
$$;

CREATE TRIGGER hosted_runtime_running_bundle_compat
BEFORE UPDATE OF runtime_version, image ON hosted_runtime
FOR EACH ROW
WHEN (
    OLD.runtime_bundle IS NOT NULL
    AND (NEW.runtime_version IS DISTINCT FROM OLD.runtime_version
         OR NEW.image IS DISTINCT FROM OLD.image)
    AND NEW.runtime_bundle IS NOT DISTINCT FROM OLD.runtime_bundle
    AND NEW.runtime_digest IS NOT DISTINCT FROM OLD.runtime_digest
)
EXECUTE FUNCTION hosted_runtime_running_bundle_compat();

-- Backfill each computer that records a release from the applied update
-- that recorded it: its newest applied update of that release since its
-- image last changed, while the computer still records that release. A
-- release a first install recorded has no update and stays unknown; the
-- rollout updates it once. Agent computers only: a few rows.
UPDATE hosted_runtime computer
SET runtime_bundle = applied.version, runtime_digest = applied.digest
FROM (
    SELECT DISTINCT ON (request.computer_id)
           request.computer_id, request.version, request.digest, request.release_version
    FROM agent_runtime_update request
    JOIN hosted_runtime owner ON owner.id = request.computer_id
    WHERE request.outcome = 'applied'
      AND request.release_version = owner.runtime_version
      AND request.finished_at >= COALESCE(owner.image_changed_at, '-infinity')
    ORDER BY request.computer_id, request.finished_at DESC
) applied
WHERE computer.id = applied.computer_id
  AND computer.runtime_bundle IS NULL
  AND computer.runtime_version IS NOT DISTINCT FROM applied.release_version;

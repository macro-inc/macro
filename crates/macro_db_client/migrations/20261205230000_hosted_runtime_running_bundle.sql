-- What a computer runs, by bundle: the source commit and digest an applied
-- install or update put there. `runtime_version` stays the release that
-- bundle was, when it was one. Both NULL: unknown (a new image, a failed
-- rollback, a lost outcome). A release with no bundle is a row written
-- before bundles were recorded, read as unknown. Nullable adds are
-- metadata-only; wait for the lock no longer than this.
SET LOCAL lock_timeout = '3s';

ALTER TABLE hosted_runtime
    ADD COLUMN runtime_bundle TEXT,
    ADD COLUMN runtime_digest TEXT;

-- Backfill each computer that records a release from the applied update
-- that recorded it: its newest applied update of that release since its
-- image last changed. A release a first install recorded has no update and
-- stays unknown; the rollout updates it once. Agent computers only: a few
-- rows.
UPDATE hosted_runtime computer
SET runtime_bundle = applied.version, runtime_digest = applied.digest
FROM (
    SELECT DISTINCT ON (request.computer_id)
           request.computer_id, request.version, request.digest
    FROM agent_runtime_update request
    JOIN hosted_runtime owner ON owner.id = request.computer_id
    WHERE request.outcome = 'applied'
      AND request.release_version = owner.runtime_version
      AND request.finished_at >= COALESCE(owner.image_changed_at, '-infinity')
    ORDER BY request.computer_id, request.finished_at DESC
) applied
WHERE computer.id = applied.computer_id AND computer.runtime_bundle IS NULL;

-- Identity candidates: pending vanishes and recent fresh-id arrivals with these
-- digests, and rows of replaced epochs or removed folders, at most $3 per digest.
-- Live settled rows are never candidates.
WITH requested AS MATERIALIZED (
    SELECT DISTINCT fingerprint
    FROM unnest($2::bytea[]) AS keys(fingerprint)
)
SELECT
    found.folder_id AS "folder_id!",
    found.uid_validity AS "uid_validity!",
    found.uid AS "uid!",
    found.message_id,
    found.fingerprint,
    found.flags AS "flags!",
    found.modseq,
    found.gmail_labels,
    found.fresh_since,
    found.vanished_at
FROM requested
CROSS JOIN LATERAL (
    SELECT
        folder_id,
        uid_validity,
        uid,
        message_id,
        fingerprint,
        flags,
        modseq,
        gmail_labels,
        fresh_since,
        vanished_at
    FROM imap_message_locations
    WHERE link_id = $1
        AND fingerprint = requested.fingerprint
        AND (
            vanished_at IS NOT NULL
            OR fresh_since IS NOT NULL
            -- Not yet retired by maintenance: a replaced epoch or a removed folder.
            OR NOT EXISTS (
                SELECT 1 FROM imap_state_entries f
                WHERE f.link_id = $1 AND f.kind = 'folder' AND f.key = imap_message_locations.folder_id)
            OR EXISTS (
                SELECT 1 FROM imap_folder_state fs
                WHERE fs.link_id = $1
                    AND fs.folder_id = imap_message_locations.folder_id
                    AND fs.uid_validity <> 0
                    AND fs.uid_validity <> imap_message_locations.uid_validity))
    ORDER BY vanished_at NULLS LAST, folder_id, uid_validity, uid
    LIMIT $3
) found

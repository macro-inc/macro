-- Whether anyone can work out a document's id without being given it.
--
-- Starter documents used to take UUIDv5 ids over "<owner user id>:<name>" in
-- a fixed namespace, and a user id is the owner's mail address. Holding such an
-- id proves nothing, so document access checks honor no link share (public or
-- team) on a document this returns true for; ownership and explicit grants
-- still apply. Starter documents created since take ids from a random seed and
-- are not matched.
--
-- Only version-5 ids are hashed. The namespace and names are the ones the old
-- derivation used and must never change.
CREATE FUNCTION public.document_id_is_guessable(document_id text, owner text)
RETURNS boolean
LANGUAGE sql STABLE PARALLEL SAFE
AS $$
    SELECT CASE
        WHEN substr(document_id, 15, 1) <> '5' THEN false
        ELSE document_id IN (
            SELECT encode(
                set_byte(
                    set_byte(substring(hash FROM 1 FOR 16), 6, (get_byte(hash, 6) & 15) | 80),
                    8,
                    (get_byte(hash, 8) & 63) | 128
                ),
                'hex'
            )::uuid::text
            FROM unnest(ARRAY[
                'Macro how to guide',
                'Intro to tasks',
                'Advanced task features',
                'How we use tasks at Macro'
            ]) AS starter(name)
            CROSS JOIN LATERAL digest(
                decode('3d1c5f869e4b45d2a7c86b0e2f9a1d47', 'hex')
                    || convert_to(owner || ':' || starter.name, 'UTF8'),
                'sha1'
            ) AS hash
        )
    END
$$;

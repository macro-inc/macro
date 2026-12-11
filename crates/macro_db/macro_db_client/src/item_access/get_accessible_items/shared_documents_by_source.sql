-- Every document grant of the caller's sources except a direct owner grant to
-- a user, read from idx_entity_access_document_shares, whose predicate this
-- repeats literally. Bounded by the caller's grants of that kind and the limit,
-- never by the Document table.
SELECT ea.entity_id
FROM entity_access ea
WHERE ea.source_id = ANY($1)
    AND ea.entity_type = 'document'
    AND (ea.access_level <> 'owner' OR ea.source_type <> 'user' OR ea.granted_from_project_id IS NOT NULL)
LIMIT $2

-- Loaded after documents_access.sql: documents whose public link gives
-- exactly the level the viewer's own grant gives, so only the grant shows
-- access beyond the link.
--   30 public view link and a view grant to the viewer          beyond the link
--   31 public view link and a view grant to the viewer's team   beyond the link

INSERT INTO "Document" (id, name, owner, "deletedAt") VALUES
    ('d0000000-0000-0000-0000-000000000030', 'Public and granted',      'macro|stranger@batch.test', NULL),
    ('d0000000-0000-0000-0000-000000000031', 'Public and team granted', 'macro|stranger@batch.test', NULL);

INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES
    ('d0000000-0000-0000-0000-000000000030', 'document', 'macro|viewer@batch.test',              'user', 'view'),
    ('d0000000-0000-0000-0000-000000000031', 'document', 'b0000000-0000-0000-0000-00000000ea01', 'team', 'view');

INSERT INTO "SharePermission" (id, "linkShare", "linkShareAccessLevel") VALUES
    ('share-30', 'PUBLIC', 'view'),
    ('share-31', 'PUBLIC', 'view');

INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId") VALUES
    ('d0000000-0000-0000-0000-000000000030', 'share-30'),
    ('d0000000-0000-0000-0000-000000000031', 'share-31');

-- Citations into documents with each kind of access.
--
-- People:
--   owner     owns every document
--   viewer    has a view grant on the shared and deleted documents
--   stranger  nothing
--
-- Documents d...NN and their citations f...NN:
--   01 private, shared with the viewer
--   02 anyone with the link can view
--   03 deleted, shared with the viewer
--   04 deleted, anyone with the link could view it

INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('a0000000-0000-0000-0000-00000000c001', 'owner',    'owner@citation.test',    'cus_citation_owner'),
    ('a0000000-0000-0000-0000-00000000c002', 'viewer',   'viewer@citation.test',   'cus_citation_viewer'),
    ('a0000000-0000-0000-0000-00000000c003', 'stranger', 'stranger@citation.test', 'cus_citation_stranger');

INSERT INTO "User" (id, email, macro_user_id) VALUES
    ('macro|owner@citation.test',    'owner@citation.test',    'a0000000-0000-0000-0000-00000000c001'),
    ('macro|viewer@citation.test',   'viewer@citation.test',   'a0000000-0000-0000-0000-00000000c002'),
    ('macro|stranger@citation.test', 'stranger@citation.test', 'a0000000-0000-0000-0000-00000000c003');

INSERT INTO "Document" (id, name, "fileType", owner, "deletedAt") VALUES
    ('d0000000-0000-0000-0000-00000000c001', 'Private', 'pdf', 'macro|owner@citation.test', NULL),
    ('d0000000-0000-0000-0000-00000000c002', 'Public',  'pdf', 'macro|owner@citation.test', NULL),
    ('d0000000-0000-0000-0000-00000000c003', 'Deleted', 'pdf', 'macro|owner@citation.test', now()),
    ('d0000000-0000-0000-0000-00000000c004', 'Deleted public', 'pdf', 'macro|owner@citation.test', now());

INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES
    ('d0000000-0000-0000-0000-00000000c001', 'document', 'macro|owner@citation.test',  'user', 'owner'),
    ('d0000000-0000-0000-0000-00000000c002', 'document', 'macro|owner@citation.test',  'user', 'owner'),
    ('d0000000-0000-0000-0000-00000000c003', 'document', 'macro|owner@citation.test',  'user', 'owner'),
    ('d0000000-0000-0000-0000-00000000c004', 'document', 'macro|owner@citation.test',  'user', 'owner'),
    ('d0000000-0000-0000-0000-00000000c001', 'document', 'macro|viewer@citation.test', 'user', 'view'),
    ('d0000000-0000-0000-0000-00000000c003', 'document', 'macro|viewer@citation.test', 'user', 'view');

INSERT INTO "SharePermission" (id, "linkShare", "linkShareAccessLevel") VALUES
    ('citation-public',         'PUBLIC', 'view'),
    ('citation-deleted-public', 'PUBLIC', 'view');

INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId") VALUES
    ('d0000000-0000-0000-0000-00000000c002', 'citation-public'),
    ('d0000000-0000-0000-0000-00000000c004', 'citation-deleted-public');

INSERT INTO "DocumentTextParts" (id, reference, "documentId") VALUES
    ('f0000000-0000-0000-0000-00000000c001', '{"kind":"pdf","page_index":1,"left":0.1,"top":0.2,"width":0.3,"height":0.05}', 'd0000000-0000-0000-0000-00000000c001'),
    ('f0000000-0000-0000-0000-00000000c002', '{"kind":"pdf","page_index":2,"left":0.1,"top":0.2,"width":0.3,"height":0.05}', 'd0000000-0000-0000-0000-00000000c002'),
    ('f0000000-0000-0000-0000-00000000c003', '{"kind":"pdf","page_index":3,"left":0.1,"top":0.2,"width":0.3,"height":0.05}', 'd0000000-0000-0000-0000-00000000c003'),
    ('f0000000-0000-0000-0000-00000000c004', '{"kind":"pdf","page_index":4,"left":0.1,"top":0.2,"width":0.3,"height":0.05}', 'd0000000-0000-0000-0000-00000000c004');

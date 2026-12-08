-- Word documents for the docx backfill's by-id read: two live uploaded DOCX
-- files that get named (one with two bills of materials), one that does not,
-- and named documents that are not live, uploaded DOCX files or have no bill
-- of materials.
INSERT INTO public."macro_user" ("id", "username", "email", "stripe_customer_id")
VALUES ('b1111111-1111-1111-1111-111111111111', 'owner', 'owner@example.com', 'stripe_owner');

INSERT INTO public."User" ("id", "email", "stripeCustomerId", "macro_user_id")
VALUES ('macro|owner@example.com', 'owner@example.com', 'stripe_owner', 'b1111111-1111-1111-1111-111111111111');

INSERT INTO public."Document" ("id", "name", "fileType", "owner", "uploaded", "deletedAt", "createdAt", "updatedAt")
VALUES ('docx-a', 'a', 'docx', 'macro|owner@example.com', true, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
       ('docx-b', 'b', 'docx', 'macro|owner@example.com', true, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
       ('docx-not-named', 'c', 'docx', 'macro|owner@example.com', true, NULL, '2026-11-01 00:00:00', '2026-11-03 00:00:00'),
       ('docx-trashed', 'd', 'docx', 'macro|owner@example.com', true, '2026-11-02 00:00:00', '2026-11-01 00:00:00', '2026-11-02 00:00:00'),
       ('docx-not-uploaded', 'e', 'docx', 'macro|owner@example.com', false, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
       ('pdf-named', 'f', 'pdf', 'macro|owner@example.com', true, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
       ('docx-no-bom', 'g', 'docx', 'macro|owner@example.com', true, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00');

INSERT INTO public."DocumentBom" ("id", "documentId", "createdAt", "updatedAt")
VALUES (1, 'docx-a', '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
       (2, 'docx-a', '2026-11-02 00:00:00', '2026-11-02 00:00:00'),
       (3, 'docx-b', '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
       (4, 'docx-not-named', '2026-11-01 00:00:00', '2026-11-01 00:00:00');

INSERT INTO public."BomPart" ("sha", "path", "documentBomId")
VALUES ('sha-a-old', 'word/document.xml', 1),
       ('sha-a-document', 'word/document.xml', 2),
       ('sha-a-styles', 'word/styles.xml', 2),
       ('sha-b-document', 'word/document.xml', 3),
       ('sha-c-document', 'word/document.xml', 4);

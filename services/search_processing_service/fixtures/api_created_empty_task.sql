INSERT INTO public."macro_user" ("id", "username", "email", "stripe_customer_id")
VALUES ('b3333333-3333-3333-3333-333333333333', 'owner@example.com', 'owner@example.com', 'stripe_id');

INSERT INTO public."User" ("id", "email", "stripeCustomerId", "macro_user_id")
VALUES ('macro|owner@example.com', 'owner@example.com', 'stripe_id', 'b3333333-3333-3333-3333-333333333333');

INSERT INTO public."Document" ("id", "name", "fileType", "owner")
VALUES ('empty-task', 'water the plants', 'md', 'macro|owner@example.com');

INSERT INTO public."DocumentInstance" ("revisionName", "documentId", "sha", "createdAt", "updatedAt")
VALUES ('water the plants', 'empty-task', 'sha-empty', '2019-10-16 00:00:00', '2019-10-16 00:00:00');

INSERT INTO public."document_sub_type" ("document_id", "sub_type")
VALUES ('empty-task', 'task');

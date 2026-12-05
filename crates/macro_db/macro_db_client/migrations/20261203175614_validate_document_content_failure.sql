-- Validates the checks 20261203175613 added NOT VALID. VALIDATE scans the
-- table under a SHARE UPDATE EXCLUSIVE lock, which reads and writes pass.
SET LOCAL lock_timeout = '5s';

ALTER TABLE "Document" VALIDATE CONSTRAINT "Document_contentState_check";
ALTER TABLE "Document" VALIDATE CONSTRAINT "Document_contentFailure_check";

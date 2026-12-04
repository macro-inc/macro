-- Validates the foreign key added NOT VALID in 20261204033457. VALIDATE takes
-- SHARE UPDATE EXCLUSIVE on "Project" and ROW SHARE on initiative, allowing
-- concurrent reads and writes on both tables.
SET LOCAL lock_timeout = '5s';

ALTER TABLE "Project"
    VALIDATE CONSTRAINT "Project_initiative_id_fkey";

-- Link a Drive container ("Project") 1:1 with an initiative (user-facing Project),
-- and add an inheritance-override table so any contained document, subfolder,
-- database, form, chat, email thread, or nested project can opt out of inheriting
-- access grants from its parent container chain.
--
-- "Project".initiative_id is nullable without a default, so adding it rewrites
-- nothing and deployed writers keep working. The foreign key is added NOT VALID
-- and validated in a separate migration so no table scan runs under the lock.
SET LOCAL lock_timeout = '5s';

ALTER TABLE "Project"
    ADD COLUMN initiative_id UUID;

ALTER TABLE "Project"
    ADD CONSTRAINT "Project_initiative_id_fkey"
    FOREIGN KEY (initiative_id) REFERENCES initiative (id) ON DELETE CASCADE
    NOT VALID;

CREATE TABLE entity_access_inheritance_override (
    entity_id   UUID        NOT NULL,
    entity_type TEXT        NOT NULL CHECK (
        entity_type IN (
            'document',
            'project',
            'database',
            'form',
            'chat',
            'email_thread',
            'initiative'
        )
    ),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (entity_id, entity_type)
);

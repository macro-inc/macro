-- A document's content can fail for good: `failed` in "contentState", with
-- the reason in "contentFailure" (`password_protected`, `damaged`,
-- `not_word_document`). The reason is set exactly when the state is `failed`,
-- so a writer that moves a document out of `failed` clears it.
--
-- A nullable column without a default is added without rewriting the table,
-- and the checks are added NOT VALID, so this file only holds the ALTER's lock
-- briefly; the next migration validates them. The code deployed before this
-- one never writes `failed` or the reason, so its writes pass both checks.
SET LOCAL lock_timeout = '5s';

ALTER TABLE "Document"
    ADD COLUMN "contentFailure" text,
    DROP CONSTRAINT "Document_contentState_check",
    ADD CONSTRAINT "Document_contentState_check"
        CHECK ("contentState" IN ('unknown', 'pending', 'ready', 'failed')) NOT VALID,
    ADD CONSTRAINT "Document_contentFailure_check" CHECK (
        ("contentState" = 'failed') = ("contentFailure" IS NOT NULL)
        AND (
            "contentFailure" IS NULL
            OR "contentFailure" IN ('password_protected', 'damaged', 'not_word_document')
        )
    ) NOT VALID;

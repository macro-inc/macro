-- Each computer's release channel (NULL: the default channel) and the
-- teammate runtime release last applied to it (NULL: its image's baked
-- runtime). Both columns are nullable without a default, so adding them
-- rewrites nothing; the foreign key and the version check are added NOT VALID
-- and validated by the next migration, outside this file's lock.
SET LOCAL lock_timeout = '3s';

ALTER TABLE hosted_runtime
    ADD COLUMN runtime_channel TEXT,
    ADD COLUMN runtime_version TEXT,
    ADD CONSTRAINT hosted_runtime_runtime_channel_fkey
        FOREIGN KEY (runtime_channel) REFERENCES release_channel (channel) ON DELETE SET NULL
        NOT VALID,
    ADD CONSTRAINT hosted_runtime_runtime_version_check CHECK (
        runtime_version ~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*)(\.(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*))*)?$'
    ) NOT VALID;

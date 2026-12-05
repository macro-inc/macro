-- Why an operator ran an admin command, as they wrote it: required of
-- destructive commands (an agent's removal), absent on every other row.
-- Free text, kept here only, never on spans or logs. A new, small table:
-- adding a nullable column rewrites nothing.
ALTER TABLE teammates_admin_audit
    ADD COLUMN reason TEXT CHECK (reason IS NULL OR (phase = 'requested' AND char_length(reason) BETWEEN 1 AND 1000));

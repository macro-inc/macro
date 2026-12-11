-- Validate after the previous transaction released its stronger lock. The
-- scan allows concurrent message reads and writes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE comms_messages VALIDATE CONSTRAINT comms_messages_parent_type_check;

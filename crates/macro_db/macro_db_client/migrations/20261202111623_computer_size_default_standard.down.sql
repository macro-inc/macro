SET LOCAL lock_timeout = '5s';
ALTER TABLE hosted_runtime ALTER COLUMN size DROP DEFAULT;
ALTER TABLE computer_reservation ALTER COLUMN size DROP DEFAULT;

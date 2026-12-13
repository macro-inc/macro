SET LOCAL lock_timeout = '1s';
SET LOCAL statement_timeout = '5s';

ALTER TABLE calendar_outlook_work
    ADD COLUMN view_page_size smallint NOT NULL DEFAULT 1000;

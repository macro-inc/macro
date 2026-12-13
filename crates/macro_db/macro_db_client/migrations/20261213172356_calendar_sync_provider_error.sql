SET LOCAL lock_timeout = '1s';
SET LOCAL statement_timeout = '5s';

ALTER TABLE calendars
    ADD COLUMN last_sync_http_status smallint,
    ADD COLUMN last_sync_graph_error_code varchar(128);

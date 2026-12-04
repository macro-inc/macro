-- Validate the grid size check added NOT VALID by the previous migration.
-- In its own transaction, the scan holds only SHARE UPDATE EXCLUSIVE, so
-- reads and writes of home_widgets go on while it runs.
SET LOCAL lock_timeout = '3s';

ALTER TABLE home_widgets VALIDATE CONSTRAINT home_widgets_grid_size;

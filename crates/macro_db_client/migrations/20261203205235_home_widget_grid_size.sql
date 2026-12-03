-- The cells a widget spans on desktop Home's grid, as its person resized it:
-- both NULL until they do, when it spans the grid at its content's height.
-- Nullable columns without a default are a catalog-only change; the check is
-- added NOT VALID and validated after, so it never blocks writes.
SET LOCAL lock_timeout = '3s';

ALTER TABLE home_widgets
    ADD COLUMN grid_columns smallint,
    ADD COLUMN grid_rows smallint;

ALTER TABLE home_widgets
    ADD CONSTRAINT home_widgets_grid_size CHECK (
        (grid_columns IS NULL AND grid_rows IS NULL)
        OR (grid_columns BETWEEN 1 AND 4 AND grid_rows BETWEEN 2 AND 12)
    ) NOT VALID;

ALTER TABLE home_widgets VALIDATE CONSTRAINT home_widgets_grid_size;

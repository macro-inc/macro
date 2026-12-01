-- A release channel's guest image: the image release (catalog SemVer,
-- `firecracker-images/releases/<version>.json`) its computers should run
-- and the one waiting to become it. Hosts stage only the images channels
-- target or have as candidates; a candidate becomes the target once every
-- admitting host holds it. NULL: the channel names no image.
-- release_channel holds a handful of rows, so checking the new columns
-- scans nothing of size; both are nullable without defaults, so nothing is
-- rewritten.
SET LOCAL lock_timeout = '3s';

ALTER TABLE release_channel
    ADD COLUMN image_version TEXT CHECK (
        image_version ~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'
    ),
    ADD COLUMN candidate_image_version TEXT CHECK (
        candidate_image_version ~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'
    );

-- Google's per-event color identifier (`colorId`) on each copy, projected onto
-- the entity from its canonical copy and onto `calendar_event_overrides` when a
-- recurring exception sets or clears its own color (`''` clears a series color
-- back to the calendar's color on that instance). Nullable so pre-rollout
-- workers continue writing without it; `GOOGLE_SNAPSHOT_NORMALIZATION_VERSION`
-- triggers one post-rollout full snapshot per Google calendar to populate
-- existing colored events and exceptions.

SET LOCAL lock_timeout = '5s';

ALTER TABLE calendar_events
    ADD COLUMN color_id text;

ALTER TABLE calendar_event_sources
    ADD COLUMN color_id text;

ALTER TABLE calendar_event_overrides
    ADD COLUMN color_id text;

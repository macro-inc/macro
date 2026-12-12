/**
 * Each pass's lanes in the order the server's catalog loads them
 * (`crates/graphql/soup_sync_stream/src/catalog.rs`), for the sync debug view to list
 * every lane from the start. The server owns the order: when the catalog
 * changes, change this list with it; `lane-order.test.ts` fails until it
 * matches the catalog's test fixture (`catalog/test/expected_lanes.json`).
 */
import type { SyncPass } from '@graphql-cache/sync-protocol';

/**
 * A lane id, or a calendar group: the server plans one lane per month window
 * it still needs, named `<prefix>-<n>` per stream (`calendar-near-0`, …).
 */
export type SyncLaneOrderEntry = string | { calendar: string };

export const SYNC_LANE_ORDER: Readonly<
  Record<SyncPass, readonly SyncLaneOrderEntry[]>
> = {
  first: [
    'channels',
    'task-projects',
    'email-shared',
    'email-recent',
    { calendar: 'calendar-near' },
    'documents-recent',
    'tasks',
    'tasks-ids',
    'task-projects-ids',
    'channels-ids',
    'documents-ids',
    'crm-companies-ids',
    'crm-contacts-ids',
    'email-shared-ids',
  ],
  second: [
    'core-rest',
    'crm-companies',
    'documents-rest',
    { calendar: 'calendar-far' },
    'email-older',
    'crm-contacts',
    'tasks-details',
    'documents-details',
    'email-content',
  ],
};

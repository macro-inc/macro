import type { Client } from '@opensearch-project/opensearch';
import { client } from '../client';
import { CALENDAR_EVENTS_ALIAS, IS_DRY_RUN } from '../constants';

/**
 * Every name a calendar event's organizer and guests go by, for typed words
 * to find the event by who is on it. Analyzed like `source_names`.
 */
export const CALENDAR_PEOPLE_NAMES_MAPPING = {
  organizer_names: { type: 'text' as const },
  attendee_names: { type: 'text' as const },
};

/**
 * Add the name fields to the live calendar events alias. The standard
 * analyzer is built in, so the index takes them in place, without a new
 * version. Documents written before hold no names until they are reindexed:
 * run the calendar events backfill (`POST /internal/backfill/calendar-events`
 * on search_processing_service) after this, once the indexer writes them.
 * From helpers/: DRY_RUN=false bun scripts/add_calendar_people_names.ts
 * Optional INDEX targets a physical index instead of the live alias.
 */
export async function addCalendarPeopleNames(
  opensearchClient: Pick<Client, 'indices'>,
  dryRun: boolean,
  index: string = CALENDAR_EVENTS_ALIAS
): Promise<void> {
  const exists = await opensearchClient.indices.exists({ index });
  if (!exists.body) {
    throw new Error(`Calendar events index "${index}" does not exist`);
  }

  if (dryRun) {
    console.log(`[DRY-RUN] Would add organizer and attendee names to ${index}`);
    return;
  }

  const response = await opensearchClient.indices.putMapping({
    index,
    body: { properties: CALENDAR_PEOPLE_NAMES_MAPPING },
  });
  if (!response.body.acknowledged) {
    throw new Error(`Failed to add people names mapping to ${index}`);
  }
  console.log(`${index}: organizer_names and attendee_names mapped`);
}

if (import.meta.main) {
  await addCalendarPeopleNames(client(), IS_DRY_RUN, process.env.INDEX);
}

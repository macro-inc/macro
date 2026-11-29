import type { EntityData } from '@entity';
import { match } from 'ts-pattern';
import type { HomeTab } from '../types';

/**
 * Mirror of the Home tabs' server-side membership for a mapped row, used as
 * the Home query's `meta.insertFilter`. Optimistic GraphQL feed inserts
 * (`feed-inserts.ts`) add a row to every matching Soup list, and only this
 * filter tells them which tab a row belongs to — without it a noise email
 * lands in the Signal feed (and vice versa) until an unrelated refetch
 * corrects it. Emails are matched on the server-computed `isSignal` carried by
 * the soup payload; a row cached before the field shipped matches neither tab
 * and waits for the next fetch. The server response is never filtered through
 * this, so a miss can only delay an optimistic insert, not hide a row.
 */
export function entityMatchesHomeTab(
  entity: EntityData,
  tab: HomeTab
): boolean {
  return match(tab)
    .with('signal', () => entity.type !== 'email' || entity.isSignal === true)
    .with('noise', () => entity.type === 'email' && entity.isSignal === false)
    .exhaustive(() => false);
}

import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import type { SearchWait } from '../core/search-unmatched';

/** What Search says while a typed search waits, by why it waits. */
export function searchWaitMessage(reason: SearchWait): string {
  return match(reason)
    .with('left-out', () => t('searchResults.waitsLeftOut'))
    .with('sender', () => t('searchResults.waitsSender'))
    .with('unfinished', () => t('searchResults.waitsUnfinished'))
    .exhaustive();
}

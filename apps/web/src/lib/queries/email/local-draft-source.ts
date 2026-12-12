import type { LocalDraft } from '@app/features/email-compose/core/local-draft';
import type {
  FieldFilters,
  QueryState,
} from '@app/features/next-soup/filters/filter-store/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { hashKey } from '@tanstack/solid-query';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { authKeys } from '../auth/keys';
import type { UserInfoData } from '../auth/user-info';
import { queryClient } from '../client';
import type { LocalDraftListOptions } from './local-draft-store';
import { listLocalDrafts, localDraftStore } from './local-drafts';

export { localDraftEntities } from './local-draft-entities';

const userInfoHash = hashKey(authKeys.userInfo.queryKey);

/**
 * What `listLocalDrafts` reads from `userInfo`: the signed-in account, and
 * whether this document confirmed it with the server (which gates taking
 * storage over from another account).
 */
function storageIdentity(): string {
  const state = queryClient.getQueryState<UserInfoData>(
    authKeys.userInfo.queryKey
  );
  const user = state?.data;
  if (!state || !user?.authenticated || !user.id) return '';
  return `${user.id}:${state.dataUpdatedAt >= performance.timeOrigin}`;
}

/**
 * A bounded name for why listing local drafts failed, for its span:
 * `signed_out` before the session query names an account (the identity change
 * that follows lists again), `fenced` when another sign-in or sign-out ended
 * this document's draft session (it stays empty until a reload), `timeout`,
 * `storage` for an IndexedDB refusal (its DOMException name goes on the span
 * too), else `unknown`. The error's message never leaves.
 */
export function draftListFailureKind(
  error: unknown
): 'signed_out' | 'fenced' | 'timeout' | 'storage' | 'unknown' {
  const message = error instanceof Error ? error.message : String(error);
  if (message.includes('Sign in to save drafts')) return 'signed_out';
  if (message.includes('no longer active')) return 'fenced';
  if (/timed? ?out/i.test(message)) return 'timeout';
  if (error instanceof DOMException) return 'storage';
  return 'unknown';
}

/** Account-scoped local data source; notifications are invalidations, never the truth. */
export function createLocalDraftSource(
  enabled: Accessor<boolean>,
  options?: LocalDraftListOptions
) {
  const [drafts, setDrafts] = createSignal<LocalDraft[]>([]);
  const [ready, setReady] = createSignal(false);
  let generation = 0;
  let disposed = false;
  let failed = false;
  const refresh = async () => {
    const request = ++generation;
    if (!enabled()) {
      setDrafts([]);
      setReady(true);
      return;
    }
    const span = Telemetry.span('email.drafts.discover');
    try {
      const entries = await listLocalDrafts(options);
      span.setAttr('email.draft_count', entries.length);
      span.setAttr('email.drafts.outcome', 'listed');
      if (!disposed && request === generation) {
        failed = false;
        setDrafts(entries.sort((a, b) => b.updatedAt - a.updatedAt));
      }
    } catch (error) {
      const kind = draftListFailureKind(error);
      span.setAttr('email.drafts.outcome', kind);
      span.setAttr('error.type', kind);
      if (error instanceof Error || error instanceof DOMException)
        span.setAttr('error.name', error.name);
      // Both are expected states, not storage failures: a tab lists before
      // its session query answers, and a fenced session lists nothing until
      // the reload it asks for.
      if (kind !== 'signed_out' && kind !== 'fenced')
        span.error(`Unable to read local email drafts: ${kind}`);
      if (!disposed && request === generation) {
        failed = true;
        setDrafts([]);
      }
    } finally {
      span.end();
      if (!disposed && request === generation) setReady(true);
    }
  };
  // Notifications can arrive mid-disposal (an observer removed by navigation),
  // where reading `enabled` re-runs the disposing owner's stale memos.
  let scheduled = false;
  const scheduleRefresh = () => {
    if (scheduled) return;
    scheduled = true;
    queueMicrotask(() => {
      scheduled = false;
      if (!disposed) fireAndForget(refresh(), 'email-local-drafts');
    });
  };
  const unsubscribe = localDraftStore.subscribe(scheduleRefresh);
  // Observer and fetch-status events leave the identity unchanged, and fire
  // many times a second while views mount. A signed-in listing that failed
  // (storage unavailable) still retries on them, as nothing else would.
  let identity = storageIdentity();
  const auth = queryClient.getQueryCache().subscribe((event) => {
    if (event.query.queryHash !== userInfoHash) return;
    const next = storageIdentity();
    if (next === identity && !(failed && next)) return;
    identity = next;
    scheduleRefresh();
  });
  onCleanup(() => {
    disposed = true;
    unsubscribe();
    auth();
  });
  createEffect(
    on(enabled, () => {
      fireAndForget(refresh(), 'email-local-drafts');
    })
  );
  return { drafts: () => (enabled() ? drafts() : []), ready };
}

/** Server email filters also apply to recovery rows, which never visit that server. */
export function localDraftMatchesFilters(
  draft: LocalDraft,
  query: QueryState
): boolean {
  if (query.emailView === 'sent') return false;
  const matches = (filters: FieldFilters, exclude: boolean) => {
    const fields: [string[] | undefined, (string | undefined)[]][] = [
      [filters.emailLinkId, [draft.inboxId]],
      [filters.threadId, [draft.threadId, draft.serverThreadId]],
      [filters.emailSender, [draft.senderEmail]],
      [filters.emailProjectId, []],
    ];
    for (const [selected, actual] of fields) {
      if (!selected?.length) continue;
      const match = actual.some(
        (value) => value !== undefined && selected.includes(value)
      );
      if (exclude ? match : !match) return false;
    }
    const values: [boolean | undefined, boolean][] = [
      [filters.emailSeen, true],
      [filters.emailDone, false],
      [filters.emailImportance, true],
      [filters.emailCalendarOnly, false],
    ];
    for (const [selected, actual] of values) {
      if (
        selected !== undefined &&
        (exclude ? selected === actual : selected !== actual)
      )
        return false;
    }
    if (filters.emailShared === 'only' && !exclude) return false;
    const range = filters.emailUpdatedAt;
    if (range) {
      const time = draft.updatedAt;
      const match =
        (!range.gt || time > Date.parse(range.gt)) &&
        (!range.gte || time >= Date.parse(range.gte)) &&
        (!range.lt || time < Date.parse(range.lt)) &&
        (!range.lte || time <= Date.parse(range.lte));
      if (exclude ? match : !match) return false;
    }
    return true;
  };
  return matches(query.include, false) && matches(query.exclude, true);
}

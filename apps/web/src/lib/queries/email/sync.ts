import { toast } from '@core/component/Toast/Toast';
import { ENABLE_INBOX_SYNC_STATUS } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { revalidateMailFolderLists } from '@queries/soup/graphql/mail-list-revalidation';
import { invalidateAllSoup } from '@queries/soup/normalized-cache';
import { BackfillStatus } from '@service-email/generated/schemas/backfillStatus';
import type { RefreshEmailEvent } from '@service-email/generated/schemas/refreshEmailEvent';
import { RefreshEmailEventOneOfOneoneEvent } from '@service-email/generated/schemas/refreshEmailEventOneOfOneoneEvent';
import { RefreshEmailEventOneOfOnethreeEvent } from '@service-email/generated/schemas/refreshEmailEventOneOfOnethreeEvent';
import { leadingAndTrailing, throttle } from '@solid-primitives/scheduled';
import { clearBackfillProgress, setBackfillProgress } from './backfill';
import { emailKeys } from './keys';
import { refreshEmailLabels } from './labels';
import { invalidateEmailLinks } from './link';

const BACKFILL_SOUP_REFRESH_INTERVAL = 5_000;

const throttledBackfillSoupRefresh = leadingAndTrailing(
  throttle,
  invalidateAllSoup,
  BACKFILL_SOUP_REFRESH_INTERVAL
);

const throttledFolderRefresh = leadingAndTrailing(
  throttle,
  () => fireAndForget(revalidateMailFolderLists(), 'email-folders'),
  BACKFILL_SOUP_REFRESH_INTERVAL
);

// The gateway double-encodes the payload, so callers must JSON-parse `data.data`
// (via `withParsedWebsocketPayload`) before passing it here.
function asRefreshEmailEvent(payload: unknown): RefreshEmailEvent | undefined {
  return typeof payload === 'object' &&
    payload !== null &&
    typeof (payload as { event?: unknown }).event === 'string'
    ? (payload as RefreshEmailEvent)
    : undefined;
}

/**
 * Handles `refresh_email` websocket events. Steady-state mutations
 * (`upsert_message`, `update_labels`, `delete_message`) already invalidate soup
 * through the notification-driven path. Spam/Trash lists have no local folder
 * membership, so read them again without refetching cache-maintained views.
 *
 * Backfill produces no notifications, so these are its only refresh signals.
 * `backfill_progress` carries live progress: it refetches soup (throttled,
 * because the backend emits one event per batch of threads) and on `complete`
 * refetches the links list so the inbox's `sync_status` settles out of
 * `SYNCING`, with a toast. The `backfill` event carries a folder import's
 * completion, without thread counts, or a legacy job's failure. `photo_synced` refetches the links list so the inbox's derived
 * `photo_url` lands once its self-contact photo finishes uploading.
 * `focus_updated` belongs to the mounted Focus list (see `useEmailFocusQuery`).
 * `label_catalog_updated` reads the label catalog again, for a label added,
 * renamed or removed in the mailbox itself or from another Macro tab.
 */
export function handleRefreshEmail(payload: unknown): void {
  const event = asRefreshEmailEvent(payload);
  if (!event) return;

  if (
    event.event === 'upsert_message' ||
    event.event === 'update_labels' ||
    event.event === 'delete_message'
  ) {
    throttledFolderRefresh();
    queryClient.invalidateQueries({
      queryKey: emailKeys.composeDraftState._def,
    });
    return;
  }

  // An inbox finished its async teardown — drop its now-deleted threads and
  // settle its links row. This is the only reliable signal that teardown is
  // done; refetching on the delete request itself races the cascade delete.
  if (event.event === 'link_removed') {
    clearBackfillProgress(event.link_id);
    invalidateAllSoup();
    fireAndForget(revalidateMailFolderLists(), 'email-folders');
    invalidateEmailLinks();
    return;
  }

  if (event.event === 'label_catalog_updated') {
    fireAndForget(
      refreshEmailLabels(
        event.traceparent
          ? Telemetry.remoteContext(event.traceparent)
          : undefined
      ),
      'email.labels.refresh'
    );
    return;
  }

  // The inbox's own photo finished uploading; refetch links to pick up the
  // newly-derived `photo_url`.
  if (event.event === RefreshEmailEventOneOfOneoneEvent.photo_synced) {
    invalidateEmailLinks();
    return;
  }

  // Folder imports (IMAP) have no thread counts, so they send completion
  // here; legacy jobs also send failure here. Counted jobs report progress
  // and completion as `backfill_progress` instead.
  if (event.event === 'backfill') {
    if (event.status === BackfillStatus.complete) {
      throttledBackfillSoupRefresh();
      throttledFolderRefresh();
      clearBackfillProgress(event.link_id);
      invalidateEmailLinks();
      return;
    }
    if (event.status === BackfillStatus.failed) {
      clearBackfillProgress(event.link_id);
      invalidateEmailLinks();
      if (ENABLE_INBOX_SYNC_STATUS) {
        toast.failure('Inbox sync failed');
      }
    }
    return;
  }

  // Live backfill progress. Record `completed_threads`/`total_threads` for the
  // progress UI and keep soup fresh (throttled, one event per batch). On
  // completion, drop the progress entry and settle the links row out of
  // `SYNCING` with a toast.
  if (event.event === RefreshEmailEventOneOfOnethreeEvent.backfill_progress) {
    throttledBackfillSoupRefresh();
    throttledFolderRefresh();

    if (event.status === BackfillStatus.complete) {
      clearBackfillProgress(event.link_id);
      invalidateEmailLinks();
      if (ENABLE_INBOX_SYNC_STATUS) {
        toast.success('Inbox synced');
      }
    } else {
      setBackfillProgress(
        event.link_id,
        event.completed_threads,
        event.total_threads
      );
    }
  }
}

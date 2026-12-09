import { t } from '@app/lib/i18n';
import { Spinner } from '@ui';
import { Show } from 'solid-js';

/** Keep backfill progress visible while events arrive and the grid is usable. */
export function SyncStatus(props: { syncing: boolean }) {
  return (
    <Show when={props.syncing}>
      <div
        role="status"
        class="flex shrink-0 items-center gap-3 border-b border-edge-muted bg-surface px-4 py-3"
      >
        <Spinner size="sm" decorative class="text-accent" />
        <div class="flex min-w-0 flex-col gap-0.5">
          <span class="text-sm font-medium text-ink">
            {t('calendar.syncingTitle')}
          </span>
          <span class="text-xs text-ink-muted">
            {t('calendar.syncingDescription')}
          </span>
        </div>
      </div>
    </Show>
  );
}

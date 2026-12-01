import { Card } from '@app/features/agent-cards/components/kit/card';
import { t } from '@app/lib/i18n';
import { For } from 'solid-js';

/** Column heights of the placeholder chart, as fractions of its height. */
const BARS = [0.42, 0.66, 0.5, 0.82, 0.6, 0.94, 0.72];

/**
 * What a view's place in the transcript holds while the agent is still
 * making it: a card the size of a chart, its title and columns shimmering.
 * The view replaces it once the server has decoded it; nothing here reads
 * the model's half-written arguments.
 */
export function ViewSkeleton() {
  return (
    <Card width="wide" busy data-agent-card="view-skeleton">
      <div
        role="status"
        aria-label={t('generativeUi.loading')}
        class="flex min-w-0 flex-col gap-4 px-4 pt-4 pb-4"
      >
        <div class="flex flex-col gap-2">
          <span class="skeleton-shimmer block h-3 w-2/5 rounded-full bg-skeleton" />
          <span class="skeleton-shimmer block h-2.5 w-1/4 rounded-full bg-skeleton opacity-70" />
        </div>
        <div class="flex h-32 items-end gap-2 border-b border-edge-muted pb-px">
          <For each={BARS}>
            {(height) => (
              <span
                class="skeleton-shimmer block flex-1 rounded-t-[4px] bg-skeleton"
                style={{ height: `${height * 100}%` }}
              />
            )}
          </For>
        </div>
        <span class="text-xs text-ink-extra-muted" aria-hidden="true">
          {t('generativeUi.loading')}
        </span>
      </div>
    </Card>
  );
}

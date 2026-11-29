import { t } from '@app/lib/i18n';
import BlockedByIcon from '@icon/system/regular/task-blocked-by.svg';
import BlockingIcon from '@icon/system/regular/task-blocking.svg';
import { For, Match, Switch } from 'solid-js';
import type { TaskDependencyDisplayProperty } from '../core/task-dependencies';

/** Optional display properties; hosts opt in explicitly, without changing task status. */
export function TaskDependencyCounts(props: {
  properties: readonly TaskDependencyDisplayProperty[];
  blockedBy: number;
  blocking: number;
}) {
  return (
    <span class="inline-flex shrink-0 items-center gap-3 text-xs text-ink-muted">
      <For each={props.properties}>
        {(property) => (
          <Switch>
            <Match when={property === 'blockedBy' && props.blockedBy > 0}>
              <span
                class="inline-flex items-center gap-1"
                aria-label={t('entityActions.taskBlockedByCount', {
                  count: props.blockedBy,
                })}
              >
                <BlockedByIcon class="size-3 text-red" />
                {props.blockedBy}
              </span>
            </Match>
            <Match when={property === 'blocking' && props.blocking > 0}>
              <span
                class="inline-flex items-center gap-1"
                aria-label={t('entityActions.taskBlockingCount', {
                  count: props.blocking,
                })}
              >
                <BlockingIcon class="size-3 text-ink-muted" />
                {props.blocking}
              </span>
            </Match>
          </Switch>
        )}
      </For>
    </span>
  );
}

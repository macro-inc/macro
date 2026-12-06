import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import RetryIcon from '@icon/system/regular/arrow-clockwise.svg';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import { badgeTriggerClasses, Spinner, Tooltip } from '@ui';
import { createSignal, Show } from 'solid-js';

/** A retry control for the dependency query, never for its host's property list. */
export function TaskDependencyErrorPill(props: {
  direction: 'blockers' | 'dependents';
  refresh: () => Promise<unknown>;
  announce?: boolean;
  size?: 'xs' | 'sm';
}) {
  const [retrying, setRetrying] = createSignal(false);
  const retry = async () => {
    if (retrying()) return;
    setRetrying(true);
    try {
      await props.refresh();
    } finally {
      setRetrying(false);
    }
  };
  const tooltip = () =>
    t(
      props.direction === 'blockers'
        ? 'entityActions.taskBlockedByLoadFailedTooltip'
        : 'entityActions.taskBlockingLoadFailedTooltip'
    );
  return (
    <Tooltip label={tooltip()} as="span">
      <button
        type="button"
        aria-label={tooltip()}
        disabled={retrying()}
        class={badgeTriggerClasses({
          variant: 'secondary',
          size: props.size ?? 'xs',
          class: 'min-w-0 max-w-full gap-1.5 text-failure/80 touch:min-h-9',
        })}
        onClick={(event) => {
          event.stopPropagation();
          fireAndForget(retry(), 'tasks.dependencies.retry');
        }}
      >
        <WarningIcon class="size-3 shrink-0 touch:size-4" />
        <span role={props.announce ? 'alert' : undefined} class="truncate">
          {t('entityActions.taskDependencyLoadFailed')}
        </span>
        <Show
          when={retrying()}
          fallback={<RetryIcon class="size-3 shrink-0 touch:size-4" />}
        >
          <span class="inline-flex size-3 shrink-0 touch:size-4">
            <Spinner size="sm" decorative class="size-full" />
          </span>
        </Show>
      </button>
    </Tooltip>
  );
}

import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildSimpleEntityUrl } from '@core/util/url';
import LockIcon from '@icon/system/regular/lock.svg';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import { Match, Show, Switch } from 'solid-js';
import type { DependencyMember } from '../core/task-dependencies';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';

/** Never acquire a hidden task's preview or render its identity. */
export function TaskReference(
  props: DependencyMember & {
    size: 12 | 16;
    link?: boolean;
    iconOnly?: boolean;
  }
) {
  const lock = () => (
    <LockIcon
      class={
        props.size === 12
          ? 'size-3 shrink-0 text-ink-muted'
          : 'size-4 shrink-0 text-ink-muted'
      }
      aria-hidden="false"
      role="img"
      aria-label={t('entityActions.taskUnavailable')}
    />
  );
  return (
    <Switch>
      <Match when={props.visible}>
        <ReadableTaskReference {...props} lock={lock} />
      </Match>
      <Match when={true}>{lock()}</Match>
    </Switch>
  );
}

function ReadableTaskReference(
  props: DependencyMember & {
    size: 12 | 16;
    link?: boolean;
    iconOnly?: boolean;
    lock: () => import('solid-js').JSX.Element;
  }
) {
  const flow = useFlow();
  const [preview] = useItemPreview(() => ({ type: 'document', id: props.id }));
  const item = () => {
    const value = preview();
    return isAccessiblePreviewItem(value) && value.type === 'document'
      ? value
      : undefined;
  };
  const metadata = () => item()?.documentMetadata;
  const statusId = () => {
    if (props.statusId) return props.statusId;
    const status = metadata()?.properties.find(
      (property) => property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
    );
    return status?.valueType === 'SELECT_STRING'
      ? status.value?.[0]
      : undefined;
  };
  const completed = () => {
    const subtype = item()?.subType;
    return subtype?.type === 'task' && subtype.is_completed;
  };
  const icon = () => (
    <TaskStatusIcon
      statusId={statusId()}
      completed={completed()}
      blocked={props.blocked ?? metadata()?.isBlocked}
      size="xs"
      decorative
      class={props.size === 12 ? 'size-3' : 'size-4'}
      badgeSize={props.size}
    />
  );
  const content = () => (
    <>
      {icon()}
      <Show when={!props.iconOnly}>
        <span class="min-w-0 truncate max-w-37.5">
          {item()?.name || t('entityActions.taskUntitled')}
        </span>
      </Show>
    </>
  );
  return (
    <Switch>
      <Match when={!item()}>{props.lock()}</Match>
      <Match when={props.link}>
        <a
          href={buildSimpleEntityUrl({ type: 'task', id: props.id })}
          class="inline-flex min-w-0 w-full items-center gap-1.5 px-2 py-0.5 text-xs leading-5 text-ink-muted rounded-sm hover:bg-hover"
          onClick={() =>
            fireAndForget(
              flow.task('tasks.dependencies.open', async (span) => {
                span.setAttr('task.id', props.id);
              }),
              'tasks.dependencies.open'
            )
          }
        >
          {content()}
        </a>
      </Match>
      <Match when={true}>
        <span class="inline-flex min-w-0 items-center gap-1.5">
          {content()}
        </span>
      </Match>
    </Switch>
  );
}

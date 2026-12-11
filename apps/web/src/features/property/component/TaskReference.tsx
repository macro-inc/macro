import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import LockIcon from '@icon/system/regular/lock.svg';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import { Button, type ButtonClassOptions } from '@ui';
import type { ParentProps } from 'solid-js';
import { Match, Show, Switch } from 'solid-js';
import type { DependencyMember } from '../core/task-dependencies';
import { usePropertyEntityLink } from '../hooks/usePropertyEntityLink';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import { getSelectedTaskStatus } from '../utils/typeGuards';

/** Never acquire a hidden task's preview or render its identity. */
export function TaskReference(
  props: DependencyMember & {
    size: 12 | 16;
    link?: boolean;
    iconOnly?: boolean;
    appearance?: ButtonClassOptions['appearance'];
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
    appearance?: ButtonClassOptions['appearance'];
    lock: () => import('solid-js').JSX.Element;
  }
) {
  const [preview] = useItemPreview(() => ({ type: 'document', id: props.id }));
  const item = () => {
    const value = preview();
    return isAccessiblePreviewItem(value) && value.type === 'document'
      ? value
      : undefined;
  };
  const metadata = () => item()?.documentMetadata;
  const statusId = () => {
    if (props.status) return props.status;
    const status = metadata()?.properties.find(
      (property) => property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
    );
    return status ? getSelectedTaskStatus(status) : undefined;
  };
  const completed = () => {
    const subtype = item()?.subType;
    return subtype?.type === 'task' && subtype.is_completed;
  };
  const icon = () => (
    <TaskStatusIcon
      status={statusId()}
      completed={completed()}
      blocked={props.blocked ?? metadata()?.isBlocked}
      size="xs"
      decorative
      class={props.size === 12 ? 'size-3' : 'size-4'}
      badgeSize={props.size === 12 ? 'sm' : 'md'}
    />
  );
  const content = () => (
    <>
      {icon()}
      <Show when={!props.iconOnly}>
        <span class="min-w-0 truncate">
          {item()?.name || t('entityActions.taskUntitled')}
        </span>
      </Show>
    </>
  );
  return (
    <Switch>
      <Match when={!item()}>{props.lock()}</Match>
      <Match when={props.link}>
        <TaskReferenceButton
          taskId={props.id}
          appearance={props.appearance}
          title={item()?.name || t('entityActions.taskUntitled')}
        >
          {content()}
        </TaskReferenceButton>
      </Match>
      <Match when={true}>
        <span class="inline-flex min-w-0 max-w-full items-center gap-1.5">
          {content()}
        </span>
      </Match>
    </Switch>
  );
}

/** Share chip navigation, including focus preservation and Shift-click splits. */
function TaskReferenceButton(
  props: ParentProps<{
    taskId: string;
    appearance?: ButtonClassOptions['appearance'];
    title: string;
  }>
) {
  const { open, canOpen } = usePropertyEntityLink(() => ({
    entity_id: props.taskId,
    entity_type: 'TASK',
  }));
  const navigation = useSplitNavigationHandler<HTMLButtonElement>(open);
  return (
    <Button
      variant="ghost"
      appearance={props.appearance}
      size="xs"
      class="min-w-0 max-w-full w-full justify-start gap-1.5 px-2 py-0.5 text-xs leading-5 text-ink-muted rounded-sm"
      disabled={!canOpen()}
      tooltip={props.title}
      {...navigation}
    >
      {props.children}
    </Button>
  );
}

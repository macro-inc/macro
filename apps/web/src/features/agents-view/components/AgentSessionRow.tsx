import { ViewSidebar } from '@app/components/view-shell';
import { formatLocale, t } from '@app/lib/i18n';
import { cn, pressHandlers } from '@ui';
import { children, type JSX, Show } from 'solid-js';
import type { ConversationState } from '../core/conversation-state';

/** One line: status glyph, title, then the age and trailing marks. */
export function AgentSessionRow(props: {
  id: string;
  /** The row button's id, for a list that points at its focused row. */
  domId?: string;
  title: string;
  kind: 'chat' | 'code';
  /** An agent session's state; a legacy chat has none. */
  state?: ConversationState;
  leading: JSX.Element;
  trailing?: JSX.Element;
  /** Takes the unread dot's place on hover, above the row's own button. */
  hoverAction?: JSX.Element;
  timestamp: string;
  unread?: boolean;
  failed?: boolean;
  active?: boolean;
  /** The list's keyboard focus, which is not DOM focus. */
  focused?: boolean;
  /** Show the age without hover, for a list used by touch. */
  showAge?: boolean;
  onOpen?: (event: MouseEvent) => void;
}) {
  const hoverAction = children(() => props.hoverAction);
  const description = () => {
    const labels: string[] = [];
    if (props.failed) labels.push(t('agentWork.rowFailed'));
    else if (props.state === 'working' || props.state === 'starting')
      labels.push(t('agentWork.rowWorking'));
    else if (props.state === 'waiting') labels.push(t('agentWork.rowWaiting'));
    if (props.unread) labels.push(t('agentWork.rowUnread'));
    if (labels.length === 0) return undefined;
    return new Intl.ListFormat(formatLocale(), {
      style: 'short',
      type: 'unit',
    }).format(labels);
  };
  const unreadDot = (hideOnHover: boolean) => (
    <Show when={props.unread}>
      <span
        aria-label={t('agentWork.rowUnread')}
        class={cn(
          'pointer-events-none relative size-1.5 shrink-0 rounded-full bg-accent',
          hideOnHover &&
            'group-focus-within/agent-session:hidden group-hover/agent-session:hidden'
        )}
      />
    </Show>
  );
  return (
    <ViewSidebar.Item
      as="div"
      active={props.active}
      class={cn(
        'group/agent-session relative text-ink',
        props.focused && !props.active && 'not-touch:bg-hover'
      )}
      data-agent-session-row={props.id}
      data-kind={props.kind}
      data-session-state={props.state}
    >
      <button
        id={props.domId}
        type="button"
        class="absolute inset-0 rounded-lg outline-none focus-visible:outline-2 focus-visible:outline-accent"
        aria-label={props.title}
        aria-description={description()}
        aria-current={props.active ? 'page' : undefined}
        {...pressHandlers((event) => props.onOpen?.(event))}
      />
      <ViewSidebar.Icon class="pointer-events-none relative text-ink-muted">
        {props.leading}
      </ViewSidebar.Icon>
      <span class="pointer-events-none relative min-w-0 flex-1 truncate font-normal">
        {props.title}
      </span>
      <span
        data-agent-session-age
        class={cn(
          'pointer-events-none relative hidden shrink-0 text-xs text-ink-extra-muted tabular-nums group-focus-within/agent-session:block group-hover/agent-session:block',
          props.showAge && 'block',
          // A list's keyboard focus shows the age as hover does.
          props.focused && 'not-touch:block'
        )}
      >
        {props.timestamp}
      </span>
      {props.trailing}
      <Show when={hoverAction()} fallback={unreadDot(false)}>
        {/* One slot for both, so nothing moves as the row is hovered. The
            action stays in the tab order, shown while focused. */}
        <span class="relative flex size-5 shrink-0 items-center justify-center">
          {unreadDot(true)}
          <span class="invisible absolute inset-0 flex items-center justify-center group-focus-within/agent-session:visible group-hover/agent-session:visible">
            {hoverAction()}
          </span>
        </span>
      </Show>
    </ViewSidebar.Item>
  );
}

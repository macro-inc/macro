import { ViewSidebar } from '@app/components/view-shell';
import { cn, pressHandlers } from '@ui';
import { children, type JSX, Show } from 'solid-js';
import {
  type ConversationState,
  conversationStateLabel,
} from '../core/conversation-state';

/** One line: status glyph, title, then the hover age and trailing marks. */
export function AgentSessionRow(props: {
  id: string;
  /** The row button's id, for a list that points at its focused row. */
  domId?: string;
  title: string;
  kind: 'chat' | 'code';
  state: ConversationState;
  leading: JSX.Element;
  trailing?: JSX.Element;
  /** Shown at the row's end on hover, above the row's own button. */
  hoverAction?: JSX.Element;
  timestamp: string;
  unread?: boolean;
  failed?: boolean;
  active?: boolean;
  /** The list's keyboard focus, which is not DOM focus. */
  focused?: boolean;
  onOpen?: (event: MouseEvent) => void;
}) {
  const hoverAction = children(() => props.hoverAction);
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
        aria-description={[
          props.failed
            ? 'Last turn failed'
            : conversationStateLabel(props.state),
          props.unread ? 'Unread' : undefined,
        ]
          .filter(Boolean)
          .join(' · ')}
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
          // A list's keyboard focus shows the age as hover does.
          props.focused && 'not-touch:block'
        )}
      >
        {props.timestamp}
      </span>
      {props.trailing}
      <Show when={hoverAction()}>
        <span class="relative hidden shrink-0 group-hover/agent-session:flex">
          {hoverAction()}
        </span>
      </Show>
    </ViewSidebar.Item>
  );
}

import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { pressHandlers, Tooltip } from '@ui';
import { ConversationRowContext, type ConversationRowProps } from './context';

export function ConversationRowRoot(props: ConversationRowProps) {
  let titleElement: HTMLSpanElement | undefined;
  const description = () => {
    const labels: string[] = [];
    if (props.failed) labels.push(t('agentWork.rowFailed'));
    else if (props.state === 'working' || props.state === 'starting')
      labels.push(t('agentWork.rowWorking'));
    else if (props.state === 'waiting') labels.push(t('agentWork.rowWaiting'));
    if (props.unread) labels.push(t('agentWork.rowUnread'));
    return labels.join(', ');
  };

  return (
    <ConversationRowContext.Provider
      value={{
        row: props,
        setTitleElement: (element) => {
          titleElement = element;
        },
      }}
    >
      <ViewSidebar.Item
        as="div"
        active={props.active}
        class="group/conversation relative text-ink bg-(--conversation-row-overlay) [--conversation-row-overlay:transparent] not-aria-[current=page]:hover:[--conversation-row-overlay:var(--color-hover)] not-aria-[current=page]:focus-within:[--conversation-row-overlay:var(--color-hover)] group-data-[state=open]/cm-trigger:not-aria-[current=page]:[--conversation-row-overlay:var(--color-hover)] aria-[current=page]:[--conversation-row-overlay:var(--color-active)]"
        data-agent-session-row={props.id}
        data-list-find-key={props.id}
        data-kind={props.kind}
        data-session-state={props.state}
      >
        <Tooltip.Root placement="right" measureTarget={() => titleElement}>
          <Tooltip.Trigger
            as="button"
            type="button"
            class="absolute inset-0 rounded-lg outline-none focus-visible:outline-2 focus-visible:outline-accent"
            aria-label={props.title}
            aria-description={description()}
            aria-current={props.active ? 'page' : undefined}
            {...pressHandlers((event) => props.onOpen?.(event))}
          />
          <Tooltip.Portal>
            <Tooltip.Content>{props.title}</Tooltip.Content>
          </Tooltip.Portal>
        </Tooltip.Root>
        {props.children}
      </ViewSidebar.Item>
    </ConversationRowContext.Provider>
  );
}

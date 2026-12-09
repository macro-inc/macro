import { t } from '@app/lib/i18n';
import { useItemPreviewData } from '@core/component/ItemPreview';
import { MagicChip } from '@core/component/LexicalMarkdown/component/decorator/MagicChip';
import { fireAndForget } from '@core/util/fireAndForget';
import { useThreadQuery } from '@queries/email/thread';
import { isAccessiblePreviewItem } from '@queries/preview/types';
import { Match, Switch } from 'solid-js';
import { CardActions } from '../card-actions';
import {
  type AgentMailCardState,
  AgentMailCardView,
} from '../components/agent-mail-card';
import {
  type EmailThreadCardState,
  EmailThreadCardView,
} from '../components/email-thread-card';
import { EventCard } from '../components/event-card';
import type { CardAction } from '../components/kit/actions';
import { PullRequestCard } from '../components/pull-request-card';
import { ReferenceCard } from '../components/reference-card';
import { RoutineCard } from '../components/routine-card';
import { useMessageCardsHost } from '../context/message-cards';
import { emailThreadSummary } from '../core/email-thread';
import type { MessageCardRoute } from '../core/message-card-route';
import { useAgentMailSnapshotQuery } from '../queries/agent-mail';

/**
 * An email thread, loaded with the viewer's own access. Open goes to the
 * thread; replying and forwarding happen there, in its own composer.
 */
function EmailThreadCard(props: { threadId: string }) {
  const preview = useItemPreviewData(() => ({
    id: props.threadId,
    type: 'email',
  }));
  const accessible = () => isAccessiblePreviewItem(preview.item());
  const thread = useThreadQuery(
    () => props.threadId,
    () => ({
      enabled: accessible(),
      select: (data) =>
        emailThreadSummary(data.pages.flatMap((page) => page.messages)),
    })
  );
  const state = (): EmailThreadCardState => {
    const item = preview.item();
    if (item.loading) return { kind: 'loading' };
    if (item.access !== 'access') return { kind: 'unavailable' };
    const summary = thread.isSuccess ? thread.data : undefined;
    return summary ? { kind: 'loaded', summary } : { kind: 'loading' };
  };
  const actions = (): CardAction[] => [
    {
      id: 'open',
      label: t('agentCards.open'),
      onSelect: () =>
        preview.onPreviewClick('email', props.threadId, undefined, undefined),
    },
  ];
  const title = () => {
    const current = state();
    return current.kind === 'loaded'
      ? current.summary.subject
      : t('agentCards.emailThread');
  };

  return (
    <EmailThreadCardView
      state={state()}
      actions={<CardActions actions={actions()} title={title()} />}
    />
  );
}

/**
 * An email from the DM's agent teammate's own mailbox, read from the
 * snapshot the agent posted. Replying asks the agent, in this DM; the Mail
 * pane is for the team's owners and admins.
 */
function AgentMailCard(props: { snapshotId: string | undefined }) {
  const host = useMessageCardsHost();
  const agent = () => host.mailboxAgent();

  const snapshotId = () => props.snapshotId ?? '';
  const query = useAgentMailSnapshotQuery(host.agentMail, snapshotId);
  const state = (): AgentMailCardState => {
    if (!props.snapshotId) return { kind: 'unavailable' };
    if (query.isError && !query.isFetching) {
      return {
        kind: 'failed',
        onRetry: () => fireAndForget(query.refetch(), 'agent-cards'),
      };
    }
    if (!query.isSuccess) return { kind: 'loading' };
    const read = query.data;
    return read.kind === 'loaded'
      ? { kind: 'loaded', snapshot: read.snapshot }
      : { kind: 'unavailable' };
  };

  const subject = () => {
    const current = state();
    return current.kind === 'loaded'
      ? current.snapshot.subject || t('agentCards.noSubject')
      : '';
  };
  const actions = (): CardAction[] => {
    const teammate = agent();
    if (!teammate) return [];
    const list: CardAction[] = [];
    const draft = host.draftMessage;
    if (draft) {
      list.push({
        id: 'ask-reply',
        label: t('agentCards.askToReply', { agent: teammate.name }),
        onSelect: () =>
          draft(t('agentCards.replyDraft', { subject: subject() })),
      });
    }
    const openMailbox = teammate.openMailbox;
    if (openMailbox) {
      list.push({
        id: 'open-mailbox',
        label: t('agentCards.openInMailPane'),
        onSelect: openMailbox,
      });
    }
    return list;
  };

  return (
    <AgentMailCardView
      state={state()}
      agentName={agent()?.name}
      actions={<CardActions actions={actions()} title={subject()} />}
    />
  );
}

/**
 * The card a message draws for an entity an agent posted, by
 * {@link MessageCardRoute}. Routes that keep today's document or task
 * card render nothing here.
 */
export function MessageEntityCard(props: { route: MessageCardRoute }) {
  return (
    <div class="my-2 flex" data-message-entity-card={props.route.kind}>
      <Switch>
        <Match when={props.route.kind === 'event' ? props.route : undefined}>
          {(route) => (
            <EventCard
              eventId={route().eventId}
              occurrenceKey={route().occurrenceKey}
              placement="message"
            />
          )}
        </Match>
        <Match when={props.route.kind === 'routine' ? props.route : undefined}>
          {(route) => (
            <RoutineCard id={route().routineId} placement="message" />
          )}
        </Match>
        <Match
          when={props.route.kind === 'agent-session' ? props.route : undefined}
        >
          {(route) => (
            <div class="w-full max-w-xl">
              <MagicChip
                agentSessionId={route().sessionId}
                promptedMessage={null}
                status="no_messages"
              />
            </div>
          )}
        </Match>
        <Match when={props.route.kind === 'task' ? props.route : undefined}>
          {(route) => (
            <ReferenceCard
              type="document"
              id={route().taskId}
              fileType="md"
              subType="task"
            />
          )}
        </Match>
        <Match
          when={props.route.kind === 'pull-request' ? props.route : undefined}
        >
          {(route) => <PullRequestCard url={route().url} />}
        </Match>
        <Match
          when={props.route.kind === 'email-thread' ? props.route : undefined}
        >
          {(route) => <EmailThreadCard threadId={route().threadId} />}
        </Match>
        <Match
          when={props.route.kind === 'agent-mail' ? props.route : undefined}
        >
          {(route) => <AgentMailCard snapshotId={route().snapshotId} />}
        </Match>
      </Switch>
    </div>
  );
}

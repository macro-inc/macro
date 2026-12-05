import { emailSharingStoppedByAdminBody } from '@app/features/crm/email-sharing-notice';
import { providerIdentity } from '@app/features/external-chat/providers/identity';
import { t } from '@app/lib/i18n';
import { isNamedForPeople } from '@channel/group-chat-name';
import { stripLeadingReplyTargetMarkdown } from '@macro-inc/lexical-core';
import type {
  AgentProvider,
  MessageAttachmentKind,
} from '@service-notification/generated/schemas';
import { format } from 'date-fns';
import { match, P } from 'ts-pattern';
import { isEntityDiscussionEvent } from './entity-discussion';
import { GITHUB_EVENT_TYPES } from './github-event-types';
import type { UnifiedNotification } from './types';

// Helper functions for derived notification data

/** "Scout has stopped.", as the notification service words its body. */
export function stoppedAgentsText(
  agents: readonly { name: string }[],
  runtimeName: string
): string {
  const [first, second, ...rest] = agents.map((agent) => agent.name);
  if (!first) return `Agents on ${runtimeName} have stopped.`;
  if (!second) return `${first} has stopped.`;
  if (rest.length === 0) return `${first} and ${second} have stopped.`;
  return `${first} and ${rest.length + 1} others have stopped.`;
}

/**
 * Attachments of `kinds`, as a message without text says it sent them: "an
 * image", "3 images", "2 attachments" for a mix; undefined for none. The
 * notification service words pushes and the digest the same way.
 */
export function attachmentsPhrase(
  kinds: readonly MessageAttachmentKind[]
): string | undefined {
  const [first, ...rest] = kinds;
  if (!first) return undefined;
  const [one, many] = rest.every((kind) => kind === first)
    ? attachmentKindNames(first)
    : (['an attachment', 'attachments'] as const);
  return kinds.length === 1 ? one : `${kinds.length} ${many}`;
}

/** An attachment kind's name, for one and for several. */
const attachmentKindNames = (kind: MessageAttachmentKind) =>
  match(kind)
    .with('image', () => ['an image', 'images'] as const)
    .with('video', () => ['a video', 'videos'] as const)
    .with('voiceMemo', () => ['a voice memo', 'voice memos'] as const)
    .with('file', () => ['a file', 'files'] as const)
    .exhaustive(() => ['a file', 'files'] as const);

/**
 * What a message's attachments are, as a notification about it names them, or
 * null when one is something it can't name (a shared channel or company): the
 * notification then says only that the message sent an attachment. The
 * notification service maps a message's attachments the same way.
 */
export function messageAttachmentKinds(
  attachments: readonly { entity_type: string }[]
): MessageAttachmentKind[] | null {
  const kinds: MessageAttachmentKind[] = [];
  for (const { entity_type } of attachments) {
    const kind = match(entity_type)
      .with('static/image', () => 'image' as const)
      .with('static/video', () => 'video' as const)
      .with('static/audio', () => 'voiceMemo' as const)
      .with('document', () => 'file' as const)
      .otherwise(() => undefined);
    if (!kind) return null;
    kinds.push(kind);
  }
  return kinds;
}

/** A channel message as its notification records it. */
export type NotifiedMessage = {
  messageContent?: string;
  hasAttachments?: boolean;
  attachmentKinds?: readonly MessageAttachmentKind[] | null;
};

/**
 * What a channel message with no words of its own sent ("an image"), or
 * undefined when it sent nothing, such as a reply of only a quote. A
 * notification stored before it recorded kinds had attachments if it said so,
 * or if the message has no text at all, not even a quote, since a message
 * needs text or an attachment.
 */
export function onlyAttachmentsSent(
  message: NotifiedMessage
): string | undefined {
  if (message.attachmentKinds) {
    return attachmentsPhrase(message.attachmentKinds);
  }
  const hadOne =
    message.hasAttachments || message.messageContent?.trim() === '';
  return hadOne ? 'an attachment' : undefined;
}

/**
 * A message's markdown without the quotes it opens with. A reply carries a
 * quote of each message it answers, ahead of its own words, and the message
 * shows them above those words.
 */
export function withoutReplyQuotes(markdown: string): string {
  let rest = markdown;
  for (;;) {
    const next = stripLeadingReplyTargetMarkdown(rest);
    if (next === rest) return rest;
    rest = next;
  }
}

/**
 * A channel message's preview: its own words, without the quote of the message
 * it answers, which the message shows above them, or what it sent when it has
 * none ("Sent an image").
 */
export function channelMessagePreview(content: NotifiedMessage): string {
  const text = withoutReplyQuotes(content.messageContent ?? '').trim();
  if (text) return text;
  const sent = onlyAttachmentsSent(content);
  return sent ? `Sent ${sent}` : '';
}

/**
 * What a reaction did, as Slack's Activity words it: "Reacted 👍 to: …".
 * The reaction leads, so it is never cut off behind the message. A message
 * with no text of its own (only attachments) is "your message".
 */
export function reactionText(content: {
  emoji: string;
  messageContent: string;
}): string {
  const text = withoutReplyQuotes(content.messageContent).trim();
  if (!text) return `Reacted ${content.emoji} to your message`;
  return `Reacted ${content.emoji} to: ${text}`;
}

/**
 * A finished routine run's body, as the notification service words it. A run
 * refused for a disconnected app names the apps to reconnect.
 */
export function routineRunText(content: {
  outcome: 'succeeded' | 'failed';
  appsToConnect?: readonly string[];
}): string {
  if (content.outcome !== 'failed') return 'Its run finished.';
  const apps = content.appsToConnect ?? [];
  const last = apps.at(-1);
  if (!last) return 'Its run failed.';
  const rest = apps.slice(0, -1);
  const names = rest.length ? `${rest.join(', ')} and ${last}` : last;
  return `It needs ${names} connected to run. Reconnect ${rest.length ? 'them' : 'it'}.`;
}

export function getNotificationAction(n: UnifiedNotification): string {
  return (
    match(n.notification_metadata.tag)
      .with('channel_mention', () => 'mentioned you in')
      .with('document_mention', () => {
        const meta = n.notification_metadata;
        if (
          meta.tag === 'document_mention' &&
          meta.content.subType?.type === 'task'
        ) {
          return 'sent a task';
        }

        return 'sent a document';
      })
      .with(
        'mentioned_in_document_comment',
        () => 'mentioned you in a comment on'
      )
      .with(
        'replied_to_document_comment_thread',
        () => 'replied to a comment on'
      )
      .with('entity_access_requested', () => {
        // A runtime has one role to ask for: being a user of it.
        if (n.entity_type === 'harness') return 'requested to use';
        return `requested ${n.notification_metadata.tag === 'entity_access_requested' ? n.notification_metadata.content.accessLevel : ''} access to`;
      })
      .with(
        'entity_access_granted',
        () =>
          `granted you ${n.notification_metadata.tag === 'entity_access_granted' ? n.notification_metadata.content.accessLevel : ''} access to`
      )
      .with('commented_on_document', () => 'commented on')
      .with(P.union('initiative_discussion', 'crm_discussion'), () => {
        const meta = n.notification_metadata;
        if (!isEntityDiscussionEvent(meta)) return 'commented on';
        return meta.content.reason === 'mention'
          ? 'mentioned you in a comment on'
          : meta.content.reason === 'reply'
            ? 'replied to a comment on'
            : 'commented on';
      })
      .with('channel_message_send', () => 'sent a message in')
      .with('channel_message_reaction', () => 'reacted to your message in')
      .with('ai_response', () => 'AI responded')
      .with('channel_message_reply', () => 'replied in')
      .with('call_started', () => 'started a call')
      .with('channel_invite', () => 'invited you to')
      .with('channel_access_requested', () => 'asked to join')
      .with('new_email', () => 'sent a new email')
      .with('external_chat_message', () => {
        const meta = n.notification_metadata;
        if (n.sender_id || meta.tag !== 'external_chat_message')
          return 'sent a message in';
        return `New ${providerIdentity(meta.content.provider).label} message in`;
      })
      .with('invite_to_team', () => 'invited you to')
      .with('task_assigned', () => 'assigned you a task')
      // Self-set, so there is no actor — the sentence reads "Reminder about X"
      // rather than "<someone> reminded you about X".
      .with('reminder', () => 'Reminder')
      // Same shape: no actor, reads "Upcoming event · <event title>".
      .with('calendar_event_reminder', () => 'Upcoming event')
      .with('calendar_event_join_request', () => 'asked to join')
      .with('password_access_requested', () => 'requested access to')
      .with('github_pr_status_changed', () => 'updated a pull request')
      .with('github_pr_check_run', () => {
        const meta = n.notification_metadata;
        if (
          meta.tag === 'github_pr_check_run' &&
          meta.content.state === 'failed'
        ) {
          return 'failed a check on';
        }

        return 'completed a check on';
      })
      .with('github_review_requested', () => 'requested your review on')
      .with('github_pr_comment', () => 'commented on')
      .with('github_pr_mention', () => 'mentioned you in')
      .with('github_pr_review', () => 'reviewed')
      .with('inbox_reauth_required', () => 'needs reconnection')
      .with('crm_email_sharing_changed', () => 'changed')
      // The bot is the actor: "<bot> finished <session>".
      .with('agent_session_settled', () => 'finished')
      .with('agent_session_waiting_for_input', () => 'needs your answer in')
      .with('agent_session_mentioned', () => 'mentioned you in')
      // The routine is the actor: "<routine> failed".
      .with('routine_run_finished', () =>
        routineRunFailed(n) ? 'failed' : 'finished'
      )
      // The computer is the actor: "<computer> Claude sign-in expired".
      .with('agent_sign_in_expiry', () => {
        const meta = n.notification_metadata;
        if (meta.tag !== 'agent_sign_in_expiry') return 'sign-in expires soon';
        const agent = agentDisplayName(meta.content.agent);
        return match(meta.content.stage)
          .with('expires_soon', () => `${agent} sign-in expires soon`)
          .with('expires_today', () => `${agent} sign-in expires today`)
          .with('expired', () => `${agent} sign-in expired`)
          .exhaustive(() => `${agent} sign-in expires soon`);
      })
      .with('ping', () => 'pinged you')
      .with('runtime_access_removed', () => 'removed your access to')
      // The computer, or the agent teammate it runs, is the actor:
      // "<computer> is ready", "<agent> couldn't be set up".
      .with('computer_setup', () => {
        const meta = n.notification_metadata;
        if (meta.tag !== 'computer_setup') return 'is ready';
        if (meta.content.outcome.kind !== 'failed') return 'is ready';
        return meta.content.agent
          ? "couldn't be set up"
          : 'could not be set up';
      })
      .exhaustive(() => 'notified you about')
  );
}

export function getNotificationTargetName(
  n: UnifiedNotification
): string | undefined {
  const m = n.notification_metadata;
  return (
    match(m)
      .with({ tag: 'channel_invite' }, (m) => m.content.channelName)
      .with({ tag: 'channel_access_requested' }, (m) => m.content.channelName)
      .with({ tag: 'document_mention' }, (m) => m.content.documentName)
      .with(
        { tag: 'mentioned_in_document_comment' },
        (m) => m.content.documentName
      )
      .with(
        { tag: 'replied_to_document_comment_thread' },
        (m) => m.content.documentName
      )
      .with({ tag: 'initiative_discussion' }, (m) => m.content.projectName)
      .with(
        { tag: P.union('entity_access_requested', 'entity_access_granted') },
        (m) => m.content.entityName
      )
      .with({ tag: 'commented_on_document' }, (m) => m.content.documentName)
      .with({ tag: 'crm_discussion' }, (m) => m.content.recordName)
      .with({ tag: 'invite_to_team' }, (m) => m.content.teamName)
      .with({ tag: 'task_assigned' }, (m) => m.content.taskName ?? undefined)
      .with(
        { tag: P.union(...GITHUB_EVENT_TYPES) },
        (m) => `${m.content.owner}/${m.content.repo}#${m.content.number}`
      )
      .with(
        {
          tag: P.union(
            'channel_mention',
            'channel_message_send',
            'channel_message_reaction',
            'channel_message_reply'
          ),
        },
        (m) => m.content.channelName || undefined
      )
      .with({ tag: 'ai_response' }, () => undefined)
      .with({ tag: 'call_started' }, (m) => m.content.channel_name ?? undefined)
      .with({ tag: 'new_email' }, () => undefined)
      .with({ tag: 'external_chat_message' }, (m) => m.content.chatName)
      // The reminder's entity name is resolved from the notification's entity,
      // not carried in the metadata.
      .with({ tag: 'reminder' }, () => undefined)
      .with(
        {
          tag: P.union(
            'calendar_event_reminder',
            'calendar_event_join_request'
          ),
        },
        (m) => m.content.title || '(No title)'
      )
      .with({ tag: 'password_access_requested' }, (m) => m.content.itemName)
      .with({ tag: 'inbox_reauth_required' }, () => undefined)
      .with({ tag: 'crm_email_sharing_changed' }, () => undefined)
      .with({ tag: 'routine_run_finished' }, () => undefined)
      .with({ tag: 'agent_sign_in_expiry' }, () => undefined)
      .with({ tag: 'computer_setup' }, () => undefined)
      .with({ tag: 'ping' }, () => undefined)
      .with(
        {
          tag: P.union(
            'agent_session_settled',
            'agent_session_waiting_for_input',
            'agent_session_mentioned'
          ),
        },
        (m) => m.content.sessionName
      )
      .with({ tag: 'runtime_access_removed' }, (m) => m.content.runtimeName)
      .exhaustive(() => undefined)
  );
}

/**
 * The name of the channel a notification opens, as the notification names it,
 * for the channel's title until its directory record loads. Only a name
 * someone chose counts: a direct message's, or an unnamed group's (a private
 * channel, or one whose kind the notification doesn't say, named as a list of
 * people), is named for the sender, the reader among them, while the reader
 * sees it named after the others. A call names its channel for the reader.
 */
export function getNotificationChannelName(
  n: UnifiedNotification
): string | undefined {
  const m = n.notification_metadata;
  return match(m)
    .with(
      {
        tag: P.union(
          'channel_mention',
          'channel_message_send',
          'channel_message_reaction',
          'channel_message_reply',
          'document_mention',
          'channel_access_requested'
        ),
      },
      (m) =>
        match(m.content.channelType)
          .with('directMessage', () => undefined)
          .with('private', () => chosenName(m.content.channelName))
          .with('public', 'team', () => m.content.channelName || undefined)
          .exhaustive(() => chosenName(m.content.channelName))
    )
    .with({ tag: 'channel_invite' }, (m) =>
      m.content.isDirectMessage ? undefined : chosenName(m.content.channelName)
    )
    .with({ tag: 'call_started' }, (m) => m.content.channel_name || undefined)
    .with({ tag: 'ping' }, (m) =>
      n.entity_type === 'channel' ? chosenName(m.content.entityName) : undefined
    )
    .otherwise(() => undefined);
}

const chosenName = (name: string | null | undefined) =>
  name && !isNamedForPeople(name) ? name : undefined;

export function getNotificationContent(
  n: UnifiedNotification
): string | undefined {
  const m = n.notification_metadata;
  return (
    match(m)
      .with(
        {
          tag: P.union(
            'channel_mention',
            'channel_message_send',
            'channel_message_reply'
          ),
        },
        (m) => channelMessagePreview(m.content)
      )
      .with({ tag: 'channel_message_reaction' }, (m) => reactionText(m.content))
      .with({ tag: 'ai_response' }, (m) => m.content.summary)
      .with({ tag: 'call_started' }, () => undefined)
      .with({ tag: 'document_mention' }, (m) => m.content.documentName)
      .with({ tag: 'mentioned_in_document_comment' }, (m) => m.content.text)
      .with(
        { tag: 'replied_to_document_comment_thread' },
        (m) => m.content.text
      )
      .with({ tag: 'initiative_discussion' }, (m) => m.content.text)
      .with(
        { tag: P.union('entity_access_requested', 'entity_access_granted') },
        () => undefined
      )
      .with({ tag: 'commented_on_document' }, (m) => m.content.text)
      .with({ tag: 'crm_discussion' }, (m) => m.content.text)
      .with({ tag: 'new_email' }, (m) => m.content.subject)
      .with(
        { tag: 'external_chat_message' },
        (m) => `New ${providerIdentity(m.content.provider).label} message`
      )
      .with({ tag: 'task_assigned' }, (m) => m.content.taskName ?? undefined)
      .with(
        { tag: P.union('github_pr_status_changed', 'github_review_requested') },
        (m) => m.content.title || m.content.displayName
      )
      .with(
        { tag: 'github_pr_check_run' },
        (m) => m.content.checkName || m.content.title || m.content.displayName
      )
      .with(
        { tag: 'github_pr_comment' },
        (m) =>
          m.content.commentSnippet || m.content.title || m.content.displayName
      )
      .with(
        { tag: 'github_pr_mention' },
        (m) => m.content.textSnippet || m.content.title || m.content.displayName
      )
      .with(
        { tag: 'github_pr_review' },
        (m) =>
          m.content.reviewSnippet || m.content.title || m.content.displayName
      )
      .with({ tag: 'channel_invite' }, () => undefined)
      .with({ tag: 'channel_access_requested' }, () => undefined)
      .with({ tag: 'invite_to_team' }, () => undefined)
      // The description the user wrote is the whole point of a reminder.
      .with({ tag: 'reminder' }, (m) => m.content.description)
      .with({ tag: 'calendar_event_reminder' }, (m) =>
        formatCalendarReminderTime(m.content)
      )
      .with({ tag: 'calendar_event_join_request' }, () => undefined)
      .with({ tag: 'password_access_requested' }, () => undefined)
      .with({ tag: 'inbox_reauth_required' }, (m) => m.content.emailAddress)
      // Names no company or person the recipient may not see: their rules,
      // and for admins the Trash, show the rest.
      .with({ tag: 'crm_email_sharing_changed' }, (m) =>
        match(m.content.reason)
          .with('contacts_merged', () => t('crm.emailSharingChangedPeopleBody'))
          .with('stopped_by_admin', () =>
            emailSharingStoppedByAdminBody(
              m.content.trashedCompanies ?? 0,
              m.content.trashedContacts ?? 0
            )
          )
          .with('companies_merged', () => t('crm.emailSharingChangedBody'))
          .exhaustive(() => t('crm.emailSharingChangedBody'))
      )
      .with(
        { tag: 'agent_session_settled' },
        (m) => m.content.excerpt ?? undefined
      )
      .with(
        { tag: 'agent_session_waiting_for_input' },
        (m) => m.content.question
      )
      .with({ tag: 'agent_session_mentioned' }, () => undefined)
      .with({ tag: 'routine_run_finished' }, (m) => routineRunText(m.content))
      .with({ tag: 'agent_sign_in_expiry' }, (m) => {
        const agent = agentDisplayName(m.content.agent);
        const when = match(m.content.stage)
          .with('expires_soon', () => 'expires soon')
          .with('expires_today', () => 'expires today')
          .with('expired', () => 'expired')
          .exhaustive();
        return `Its ${agent} sign-in ${when}. Sign in again in Settings → Machines.`;
      })
      .with({ tag: 'ping' }, (m) => m.content.body)
      .with({ tag: 'runtime_access_removed' }, (m) =>
        stoppedAgentsText(m.content.agents, m.content.runtimeName)
      )
      // An agent teammate's: what to do with the agent, not its computer.
      .with({ tag: 'computer_setup', content: { agent: P.nonNullable } }, (m) =>
        match(m.content.outcome)
          .with({ kind: 'ready' }, () =>
            t('teamAgents.readyNoticeBody', { name: m.content.agent.name })
          )
          .with(
            { kind: 'failed' },
            ({ failureReason }) =>
              `${failureReason} ${t('teamAgents.failedNoticeBody', { name: m.content.agent.name })}`
          )
          .exhaustive()
      )
      .with({ tag: 'computer_setup' }, (m) =>
        match(m.content.outcome)
          .with(
            { kind: 'ready' },
            () =>
              'Connect your AI and finish setup, then create an agent on it.'
          )
          .with(
            { kind: 'failed' },
            ({ failureReason }) => `${failureReason} Retry from the setup flow.`
          )
          .exhaustive()
      )
      .exhaustive(() => undefined)
  );
}

/**
 * Renders the occurrence's time in the viewer's zone: "2:30 PM – 3:00 PM"
 * for timed events, "All day" otherwise. Kept in the viewer's zone — a
 * reminder is read where the user is, not where the event was created.
 */
export function formatCalendarReminderTime(content: {
  startsAt?: string | null;
  endsAt?: string | null;
  startDate?: string | null;
}): string | undefined {
  if (!content.startsAt) {
    return content.startDate ? 'All day' : undefined;
  }
  const start = format(new Date(content.startsAt), 'p');
  if (!content.endsAt) return start;
  return `${start} – ${format(new Date(content.endsAt), 'p')}`;
}

export function shouldShowNotificationTarget(n: UnifiedNotification): boolean {
  const m = n.notification_metadata;
  return (
    match(m)
      .with(
        { tag: 'channel_mention' },
        (m) => m.content.channelType !== 'directMessage'
      )
      .with(
        { tag: 'channel_message_send' },
        (m) => m.content.channelType !== 'directMessage'
      )
      .with(
        { tag: 'channel_message_reaction' },
        (m) => m.content.channelType !== 'directMessage'
      )
      .with(
        { tag: 'channel_message_reply' },
        (m) => m.content.channelType !== 'directMessage'
      )
      .with({ tag: 'ai_response' }, () => false)
      .with({ tag: 'call_started' }, () => true)
      .with({ tag: 'new_email' }, () => false)
      .with({ tag: 'external_chat_message' }, () => true)
      .with({ tag: 'task_assigned' }, () => true)
      .with({ tag: P.union(...GITHUB_EVENT_TYPES) }, () => true)
      .with({ tag: 'document_mention' }, () => true)
      .with({ tag: 'mentioned_in_document_comment' }, () => true)
      .with({ tag: 'replied_to_document_comment_thread' }, () => true)
      .with({ tag: 'initiative_discussion' }, () => true)
      .with(
        { tag: P.union('entity_access_requested', 'entity_access_granted') },
        () => true
      )
      .with({ tag: 'commented_on_document' }, () => true)
      .with({ tag: 'crm_discussion' }, () => true)
      .with({ tag: 'channel_invite' }, () => true)
      .with({ tag: 'channel_access_requested' }, () => true)
      .with({ tag: 'invite_to_team' }, () => true)
      // Shown so "Reminder" reads as being about something; a standalone
      // reminder resolves to no target name and renders without one anyway.
      .with({ tag: 'reminder' }, () => true)
      .with({ tag: 'calendar_event_reminder' }, () => true)
      .with({ tag: 'calendar_event_join_request' }, () => true)
      .with({ tag: 'password_access_requested' }, () => true)
      .with({ tag: 'inbox_reauth_required' }, () => false)
      .with({ tag: 'crm_email_sharing_changed' }, () => false)
      .with({ tag: 'routine_run_finished' }, () => false)
      .with({ tag: 'agent_sign_in_expiry' }, () => false)
      .with({ tag: 'computer_setup' }, () => false)
      .with({ tag: 'ping' }, () => false)
      .with({ tag: 'runtime_access_removed' }, () => true)
      .with(
        {
          tag: P.union(
            'agent_session_settled',
            'agent_session_waiting_for_input',
            'agent_session_mentioned'
          ),
        },
        () => true
      )
      .exhaustive(() => true)
  );
}

/** The agent's name as people see it, e.g. "Claude". */
function agentDisplayName(agent: AgentProvider): string {
  return match(agent)
    .with('claude', () => 'Claude')
    .exhaustive();
}

/**
 * Who pinged: "<sender> pinged you", where the sender is the agent or person
 * who sent it. A ping people send themselves from a script has no sender.
 */
export function pingedBy(sender: string | undefined): string {
  return sender ? `${sender} pinged you` : 'You pinged yourself';
}

/**
 * What a ping is about, as its row names it: a channel as its messages do,
 * anything else by its own name. A DM names the other person.
 */
export function pingPlace(entity: {
  type: string;
  name: string;
  channelType?: string;
}): string {
  return entity.type === 'channel' &&
    (entity.channelType === 'public' || entity.channelType === 'team')
    ? `#${entity.name}`
    : entity.name;
}

function routineRunFailed(n: UnifiedNotification): boolean {
  const meta = n.notification_metadata;
  return (
    meta.tag === 'routine_run_finished' && meta.content.outcome === 'failed'
  );
}

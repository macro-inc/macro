/**
 * Event types the notification service lets a user disable.
 * Keep this list aligned with `BLOCKABLE_NOTIFICATIONS` in
 * `services/notification_service/src/api/user_notification.rs`.
 * `email-digest-notification` and `whatsapp-mobile-notification` are
 * delivery controls, not inbox events.
 */

export const EMAIL_DIGEST_NOTIFICATION_TYPE =
  'email-digest-notification' as const;

/**
 * Turned off, WhatsApp messages stop pushing to the Macro mobile app. Desktop
 * notifications and the Inbox are unchanged. Matches the backend's
 * `MobilePushPreference::WhatsappMobileNotification`.
 */
export const WHATSAPP_MOBILE_NOTIFICATION_TYPE =
  'whatsapp-mobile-notification' as const;

export type NotificationEventGroupId =
  | 'channels'
  | 'projects'
  | 'documents'
  | 'sharing'
  | 'crm'
  | 'tasks'
  | 'calendar'
  | 'passwords'
  | 'email'
  | 'ai'
  | 'github';

export type NotificationEventDefinition = {
  type: string;
  label: string;
  description: string;
  /** Shown only with `enable-macro-computers` on. */
  macroComputers?: true;
  /** Shown only with `enable-routine-sharing` on. */
  routineSharing?: true;
};

export type NotificationEventGroup = {
  id: NotificationEventGroupId;
  label: string;
  events: readonly NotificationEventDefinition[];
};

/** Agent pings: notifications written with `macro.notifications.send`. */
export const AGENT_PINGS_EVENT_TYPE = 'ping';

export const NOTIFICATION_EVENT_GROUPS: readonly NotificationEventGroup[] = [
  {
    id: 'sharing',
    label: 'Sharing',
    events: [
      {
        type: 'entity_access_requested',
        label: 'Permission requests',
        description: 'Requests for more access to items you manage',
      },
      {
        type: 'entity_access_granted',
        label: 'Access granted',
        description: 'When a permission request is approved',
      },
    ],
  },
  {
    id: 'channels',
    label: 'Channels',
    events: [
      {
        type: 'channel_message_send',
        label: 'New messages',
        description: 'Messages in channels you belong to',
      },
      {
        type: 'channel_mention',
        label: 'Mentions',
        description: 'When someone mentions you in a channel',
      },
      {
        type: 'channel_message_reply',
        label: 'Thread replies',
        description: 'Replies in threads you are part of',
      },
      {
        type: 'channel_message_reaction',
        label: 'Message reactions',
        description: 'When someone reacts to one of your messages',
      },
      {
        type: 'channel_access_requested',
        label: 'Requests to join',
        description: 'When someone asks to join a channel you belong to',
      },
    ],
  },
  {
    id: 'documents',
    label: 'Documents',
    events: [
      {
        type: 'document_mention',
        label: 'Document mentions',
        description: 'When a document is mentioned in a channel',
      },
      {
        type: 'mentioned_in_document_comment',
        label: 'Comment mentions',
        description: 'When you are mentioned in a document comment',
      },
      {
        type: 'replied_to_document_comment_thread',
        label: 'Comment replies',
        description: 'Replies on comment threads you are part of',
      },
      {
        type: 'commented_on_document',
        label: 'New comments',
        description: 'Comments on documents you own',
      },
    ],
  },
  {
    id: 'projects',
    label: 'Projects',
    events: [
      {
        type: 'initiative_discussion',
        label: 'Discussion',
        description:
          'Mentions, replies, and comments on projects you own or are assigned to',
      },
    ],
  },
  {
    id: 'crm',
    label: 'Companies & contacts',
    events: [
      {
        type: 'crm_discussion',
        label: 'Discussion',
        description:
          'Mentions, replies, and comments on companies you own and their contacts',
      },
    ],
  },
  {
    id: 'tasks',
    label: 'Tasks',
    events: [
      {
        type: 'task_assigned',
        label: 'Assignments',
        description: 'When a task is assigned to you',
      },
    ],
  },
  {
    id: 'calendar',
    label: 'Calendar',
    events: [
      {
        type: 'calendar_event_reminder',
        label: 'Event reminders',
        description: 'When a calendar event is about to start',
      },
      {
        type: 'calendar_event_join_request',
        label: 'Requests to join',
        description:
          'When someone asks to be added to an event you shared in a channel',
      },
    ],
  },
  {
    id: 'passwords',
    label: 'Passwords',
    events: [
      {
        type: 'password_access_requested',
        label: 'Agent access requests',
        description: 'When an agent asks to use a password item you manage',
      },
    ],
  },
  {
    id: 'email',
    label: 'Email',
    events: [
      {
        type: 'new_email',
        label: 'New email',
        description: 'When a new email arrives',
      },
    ],
  },
  {
    id: 'ai',
    label: 'AI',
    events: [
      {
        type: 'ai_response',
        label: 'AI replies',
        description: 'When an AI chat responds',
      },
      {
        type: 'agent_session_settled',
        label: 'Agent finished',
        description: 'When an agent session you took part in finishes a turn',
      },
      {
        type: 'agent_session_waiting_for_input',
        label: 'Agent needs an answer',
        description: 'When your agent stops to ask you something',
      },
      {
        type: 'agent_session_mentioned',
        label: 'Agent session mentions',
        description: 'When someone mentions you in an agent session',
      },
      {
        type: 'routine_run_finished',
        label: 'Routine runs',
        description: 'When one of your routines finishes or fails a run',
      },
      {
        type: 'routine_template_updated',
        label: 'Routine template updates',
        description:
          'When a template one of your routines was made from has a new version',
        routineSharing: true,
      },
      {
        type: 'agent_sign_in_expiry',
        label: 'Computer agent sign-ins',
        description:
          "When an agent sign-in on your team's computer is about to expire",
        macroComputers: true,
      },
      {
        type: 'computer_setup',
        label: 'Computer setup',
        description:
          'When a computer you bought is ready, or could not be set up',
        macroComputers: true,
      },
      {
        type: AGENT_PINGS_EVENT_TYPE,
        label: 'Agent pings',
        description: 'When an agent or a script pings you',
      },
    ],
  },
  {
    id: 'github',
    label: 'GitHub',
    events: [
      {
        type: 'github_pr_status_changed',
        label: 'PR status',
        description: 'When a pull request changes lifecycle state',
      },
      {
        type: 'github_review_requested',
        label: 'Review requested',
        description: 'When your review is requested',
      },
      {
        type: 'github_pr_comment',
        label: 'PR comments',
        description: 'When someone comments on a pull request',
      },
      {
        type: 'github_pr_mention',
        label: 'PR mentions',
        description: 'When you are mentioned on a pull request',
      },
      {
        type: 'github_pr_review',
        label: 'PR reviews',
        description: 'When a review is submitted on your pull request',
      },
    ],
  },
];

/**
 * The events of `group` a person can set. Agent pings are left out while
 * `enable-agent-notifications` is off for them, Macro computer events while
 * `enable-macro-computers` is, and routine template events while
 * `enable-routine-sharing` is.
 */
export function listedNotificationEvents(
  group: NotificationEventGroup,
  options: {
    agentNotifications: boolean;
    macroComputers: boolean;
    routineSharing: boolean;
  }
): readonly NotificationEventDefinition[] {
  return group.events.filter(
    (event) =>
      (options.agentNotifications || event.type !== AGENT_PINGS_EVENT_TYPE) &&
      (options.macroComputers || !event.macroComputers) &&
      (options.routineSharing || !event.routineSharing)
  );
}

export const BLOCKABLE_NOTIFICATION_EVENT_TYPES: readonly string[] =
  NOTIFICATION_EVENT_GROUPS.flatMap((group) =>
    group.events.map((event) => event.type)
  );

export const MUTED_ENTITY_TYPE_LABELS: Record<string, string> = {
  calendar_event: 'Calendar event',
  call: 'Call',
  channel: 'Channel',
  channel_message: 'Thread',
  chat: 'Chat',
  document: 'Document',
  email: 'Email',
  email_thread: 'Email',
  foreign: 'GitHub',
  foreign_entity: 'GitHub',
  project: 'Folder',
  initiative: 'Project',
  crm_company: 'Company',
  crm_contact: 'Contact',
  reminder: 'Reminder',
  team: 'Team',
};

export function mutedEntityTypeLabel(itemType: string): string {
  return MUTED_ENTITY_TYPE_LABELS[itemType] ?? itemType.replace(/_/g, ' ');
}

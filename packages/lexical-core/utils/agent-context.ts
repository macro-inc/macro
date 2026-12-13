import { createHeadlessEditor } from '@lexical/headless';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import { $getRoot } from 'lexical';
import { match, P } from 'ts-pattern';
import { NodeReplacements, SupportedNodeTypes } from '../node-list';
import { $createAgentContextNode } from '../nodes/AgentContextNode';
import { ALL_TRANSFORMERS } from '../transformers';
import { buildXml } from '../transformers/xml';
import { el, type FxpNode } from '../transformers/xml/codecs';
import { markdownToEmbeddingText } from './parsers';

/**
 * Why an agent was called, and what about. Mirrors the Rust `TriggerContext`
 * in `crates/types/models/trigger_context/src/lib.rs` exactly as it arrives on the
 * wire: snake_case fields, optional fields absent rather than null.
 */
export type TriggerContext =
  | ({ kind: 'mentioned' } & DiscussionContext)
  | ({ kind: 'follow_up' } & FollowUpContext)
  | ({ kind: 'conversation' } & DiscussionContext)
  | ({ kind: 'task_assigned' } & TaskAssignedContext)
  | ({ kind: 'requested' } & RequestedContext)
  | ({ kind: 'dispatched' } & DispatchedContext)
  | ({ kind: 'routine' } & RoutineContext);

/** A person or bot, as a reader would name them. */
export type ContextPerson = {
  /** A Macro user id or a bot id. */
  id: string;
  name: string;
  /** Absent for bots and imported authors. */
  email?: string;
};

/** A file attached to a context message. */
export type ContextAttachment = {
  /** What was attached, such as `static/image`, `static/video`, or `document`. */
  entity_type: string;
  /** Its id. For a static file, the file id used in `/file/{id}`. */
  entity_id: string;
  /** Where the agent can fetch it; only static files have one. */
  url?: string;
};

/** A message the agent may read. */
export type ContextMessage = {
  id: string;
  author: ContextPerson;
  /** Internal markdown. */
  content: string;
  posted_at: string;
  /** Absent when empty. */
  attachments?: ContextAttachment[];
};

/** Messages of one discussion, oldest first. */
export type ContextThread = {
  root_id: string;
  messages: ContextMessage[];
  messages_omitted: boolean;
};

/** The discussion a message was posted in. */
export type DiscussionContext = {
  surface: DiscussionSurface;
  prompt_message_id: string;
  sender: ContextPerson;
  /** Present when the sender is an agent asking on a person's behalf. */
  agent_request?: AgentRequest;
  reply_target: ReplyTarget;
  /** Absent for a top-level channel message. */
  thread?: ContextThread;
  /** Absent when empty. */
  channel?: ContextThread[];
};

export type AgentRequest = {
  /** The person the asking agent acts for, who owns the work it starts. */
  on_behalf_of: ContextPerson;
  /** Agent-to-agent handoffs since a person last wrote, this one included. */
  hops: number;
};

export type ChannelType = 'public' | 'private' | 'direct_message' | 'team';

/** Where a discussion lives. */
export type DiscussionSurface =
  | {
      type: 'channel';
      id: string;
      /** Direct messages have none. */
      name?: string;
      channel_type: ChannelType;
    }
  | {
      type: 'document_comment';
      id: string;
      name: string;
      anchor?: CommentAnchor;
    }
  | { type: 'project_comment'; id: string; name: string }
  | { type: 'crm_company_comment'; id: string; name: string }
  | { type: 'crm_contact_comment'; id: string; name: string }
  | { type: 'call_chat'; id: string; title: string };

/** What a message answers. */
export type ReplyTarget =
  | {
      kind: 'quote';
      message_id: string;
      thread_id: string;
      preview: string;
      /** Absent when the quoted message is elsewhere or unreadable. */
      message?: ContextMessage;
    }
  | { kind: 'thread'; root_id: string }
  | { kind: 'none' };

/** Where in a document a comment thread sits. */
export type CommentAnchor =
  | { type: 'spreadsheet'; sheet_id: string; sheet_name: string; range: string }
  | {
      type: 'mark';
      mark_id: string;
      /** The marked text when the comment was posted. */
      marked_text?: string;
      /** The mark as the document reads now. */
      current?: MarkedPassage;
    }
  | { type: 'markdown_block'; block_id: string; block_type?: string }
  | { type: 'pdf_highlight'; anchor_id: string; marked_text?: string }
  | { type: 'pdf_pin'; anchor_id: string };

/** A comment mark resolved against the live document. */
export type MarkedPassage = { marked_text: string; surrounding_text: string };

/** How a follow-up was attributed to the agent. */
export type AddressedBy = 'mention' | 'explicit_reply' | 'inferred';

/** A message for a session that is already running. */
export type FollowUpContext = {
  addressed_by: AddressedBy;
  /** For an inferred message, the judge's confidence as a whole percentage. */
  confidence?: number;
  discussion: DiscussionContext;
};

/** A task handed to the agent. */
export type TaskAssignedContext = {
  task: TaskSnapshot;
  assigned_by: ContextPerson;
  assigned_at: string;
  /** The agent's own discussion on the task, where it answers. */
  discussion_id: string;
};

/** A task, read under the assigner's access. */
export type TaskSnapshot = {
  id: string;
  title: string;
  /** Description, in internal markdown. */
  markdown: string;
  status?: string;
  priority?: string;
  start?: string;
  due?: string;
  /** Absent when empty. */
  assignees?: ContextPerson[];
  project?: ProjectRef;
};

/** A project, by name. */
export type ProjectRef = { id: string; name: string };

/** A session opened from the composer. */
export type RequestedContext = {
  requested_by: ContextPerson;
  requested_at: string;
  repo_url?: string;
};

/** A task handed over by another agent. */
export type DispatchedContext = {
  /** The user whose authority the work runs under. */
  dispatched_by: ContextPerson;
  dispatched_at: string;
  /** Rust sends null when absent. */
  from_bot?: string | null;
  from_session?: string;
  repo_url?: string;
};

/** A routine run. */
export type RoutineContext = {
  routine_id: string;
  name: string;
  owner: ContextPerson;
  /** What the routine asks for, as its owner wrote it. */
  instructions: string;
  triggers: RoutineTrigger[];
  firing: RoutineFiring;
};

/** One of the ways a routine runs. */
export type RoutineTrigger =
  | { type: 'schedule'; cron: string; timezone: string }
  | { type: 'once'; at: string }
  | {
      type: 'events';
      events: string[];
      /** Absent when the routine watches every entity. */
      entity_ids?: string[];
      /** Which GitHub deliveries, for the `github` event. */
      github?: GithubWatch;
      /** Exact payload tests, as a reader would state them. */
      payload_match?: string[];
      condition?: string;
    };

/** The GitHub deliveries a routine watches. Empty lists match everything. */
export type GithubWatch = {
  events?: string[];
  actions?: string[];
  /** As `owner/name`. */
  repositories?: string[];
  include_bots: boolean;
};

/** What made a routine fire. */
export type RoutineFiring =
  | { type: 'scheduled'; scheduled_for: string; schedule: string }
  | { type: 'manual'; requested_at: string }
  | {
      type: 'event';
      event: RoutineEvent;
      /** Questions the event was checked against; it answered yes to at least one. */
      conditions?: string[];
    };

/** The GitHub pull request event behind a change. */
export type PullRequestChange = {
  url: string;
  /** Whoever merged it, on a merge; otherwise whoever acted on it. */
  github_login: string;
};

/** The event a routine fired on. */
export type RoutineEvent =
  | { event: 'document_created'; document: DocumentSnapshot }
  | { event: 'document_updated'; document: DocumentSnapshot }
  | { event: 'document_deleted'; id: string; name: string }
  | { event: 'task_created'; task: TaskSnapshot }
  | {
      event: 'task_status_changed';
      task: TaskSnapshot;
      pull_request?: PullRequestChange;
    }
  | { event: 'task_priority_changed'; task: TaskSnapshot }
  /** The event does not record which property changed. */
  | { event: 'task_property_changed'; task: TaskSnapshot }
  /** Its due time, or 9:00 on its due day in its owner's zone without one. */
  | { event: 'task_due'; task: TaskSnapshot }
  /** Its start date arrived, the same way. */
  | { event: 'task_starting'; task: TaskSnapshot }
  | { event: 'email_received'; email: EmailSnapshot }
  /** The labels are the ones the thread gained, by name. */
  | { event: 'email_labeled'; email: EmailSnapshot; labels: string[] }
  | { event: 'channel_created'; id: string; name?: string }
  | { event: 'channel_message_posted'; discussion: DiscussionContext }
  | { event: 'channel_mentioned'; discussion: DiscussionContext }
  | { event: 'channel_message_patched'; discussion: DiscussionContext }
  | {
      event: 'channel_message_attachment_created';
      discussion: DiscussionContext;
      entity_type: string;
      entity_id: string;
    }
  | { event: 'call_started'; call: CallStartedSnapshot }
  | { event: 'call_ended'; call: CallSnapshot }
  | { event: 'github'; delivery: GithubDelivery };

/** A delivery from Macro's GitHub App. */
export type GithubDelivery = {
  event: string;
  action?: string;
  /** As `owner/name`. */
  repository?: string;
  sender?: string;
  /** Without GitHub's API links; absent when too large to carry. Untrusted. */
  payload?: unknown;
};

/** A call that just started, read under the routine owner's access. */
export type CallStartedSnapshot = {
  id: string;
  title?: string;
  /** Absent for meetings outside a channel. */
  channel_id?: string;
  channel_name?: string;
  started_at: string;
  started_by: ContextPerson;
  /** People and guests who have joined so far. */
  participants: ContextPerson[];
};

/** An ended call, read under the routine owner's access. */
export type CallSnapshot = {
  id: string;
  title?: string;
  /** Absent for meetings outside a channel. */
  channel_id?: string;
  channel_name?: string;
  started_at: string;
  ended_at: string;
  /** People and guests who joined. */
  participants: ContextPerson[];
  /** Absent until an AI summary has been written. */
  summary?: string;
  /** Oldest first; absent when empty. */
  transcript?: TranscriptLine[];
  /** Whether the end of the transcript was left out. */
  transcript_omitted: boolean;
};

/** One stretch of speech in a call transcript. */
export type TranscriptLine = { speaker: string; text: string; at: string };

/** A document, read under the routine owner's access. */
export type DocumentSnapshot = {
  id: string;
  name: string;
  file_type: string;
  /** Absent for documents with no readable text. */
  text?: string;
};

/** An email, read under the routine owner's access. */
export type EmailSnapshot = {
  thread_id: string;
  subject: string;
  from: string;
  to: string[];
  received_at: string;
  /** Plain text. */
  body: string;
};

// LEGACY conversation fields. Remove these types, their renderer
// (`renderConversation` and helpers), and the matching AgentContextPrompt
// fields once every caller sends `trigger` instead.

/** A message supplied as untrusted agent context. */
export type AgentContextMessage = {
  id: string;
  senderId: string;
  /** Readable name of the sender. */
  author: string;
  content: string;
  /** RFC 3339 time the message was posted. */
  postedAt: string;
};

/** Messages of one discussion, oldest first. */
export type AgentContextThread = {
  rootId: string;
  messages: AgentContextMessage[];
  /** Some messages of the discussion were left out. */
  messagesOmitted: boolean;
};

/** What a prompt answers. */
export type AgentContextReplyTarget =
  | {
      kind: 'quote';
      messageId: string;
      threadId: string;
      preview: string;
      /** Absent when the quoted message is in another conversation. */
      message?: AgentContextMessage;
    }
  | { kind: 'thread'; threadId: string }
  | { kind: 'none' };

/** The authorized conversation a prompt was posted in. */
export type AgentContextParent = {
  type:
    | 'channel'
    | 'document'
    | 'initiative'
    | 'crm_company'
    | 'crm_contact'
    | 'call';
  id: string;
};

/** A comment mark in a markdown document. Older callers omit `type`. */
export type MarkdownCommentAnchor = {
  type?: 'markdown';
  markId: string;
  /** What the mark covered when the comment was posted; absent on threads anchored before it was captured. */
  markedText?: string;
  /** What the mark covers in the document now, when it could be resolved. */
  currentMarkedText?: string;
  /** The passage around the mark now, when it could be resolved. */
  surroundingText?: string;
};

/** A highlight on a PDF. */
export type PdfHighlightCommentAnchor = {
  type: 'pdfHighlight';
  anchorId: string;
  /** The text the highlight covers; absent when the highlight carries none. */
  markedText?: string;
};

/** A point pinned on a PDF page, which covers no text. */
export type PdfPinCommentAnchor = {
  type: 'pdfPin';
  anchorId: string;
};

/** Where in a document the comment thread a prompt was posted in sits. */
export type AgentContextAnchor =
  | MarkdownCommentAnchor
  | PdfHighlightCommentAnchor
  | PdfPinCommentAnchor
  | { type: 'spreadsheet'; sheetId: string; sheetName: string; range: string };

/** A person the session acts for or hears from. */
export type AgentContextPerson = {
  id: string;
  /** Readable name. */
  name: string;
};

/** The agent reading a prompt, as people in its discussions name it. */
export type AgentContextAgent = {
  /** Its sender id, `bot|{id}`. */
  id: string;
  /** Display name. */
  name: string;
  /** `@` handle, without the `@`. */
  handle: string;
};

/** When a prompt was sent, as the person reading the reply keeps time. */
export type AgentContextCurrentTime = {
  /** ISO 8601 timestamp carrying the time zone's UTC offset. */
  iso: string;
  /** The same instant written out, e.g. "Thursday, September 24, 2026, 4:03 PM". */
  local: string;
  /** IANA zone of the user's primary calendar; absent when unknown, and `iso` is UTC. */
  timeZone?: string;
};

/** Input used to compose an agent prompt with private conversation context. */
export type AgentContextPrompt = {
  promptMarkdown: string;
  /** Trusted session instructions supplied by the agent harness. */
  instructions?: string;
  /** The agent reading the prompt, so it knows its own name. Supplied by the harness. */
  agent?: AgentContextAgent;
  /** Whose access the session runs with. Supplied by the harness. */
  owner?: AgentContextPerson;
  /** Who sent the prompt; absent when a bot sent it on nobody's behalf. */
  sender?: AgentContextPerson;
  /** Now, so relative dates and date chips resolve. Supplied by the harness. */
  currentTime?: AgentContextCurrentTime;
  /**
   * Why the agent was called. Supplied by the trigger pipeline, never by the
   * prompt's author. Cannot be combined with the legacy fields below.
   */
  trigger?: TriggerContext;
  /** LEGACY. Supplied by the message service, never by the prompt's author. */
  parent?: AgentContextParent;
  anchor?: AgentContextAnchor;
  replyTarget?: AgentContextReplyTarget;
  /** The prompting message, marked where it appears in the context. */
  promptMessageId?: string;
  /** The discussion the prompt was posted in, through the prompt. */
  thread?: AgentContextThread;
  /** Other channel activity, grouped by discussion, oldest first. */
  channel?: AgentContextThread[];
};

const text = (value: string): FxpNode => ({ '#text': value });
const note = (value: string): FxpNode => el('note', [text(value)]);

/** Attributes with the absent ones dropped. */
function present(
  values: Record<string, string | undefined>
): Record<string, string> {
  return Object.fromEntries(
    Object.entries(values).filter(
      (entry): entry is [string, string] => entry[1] !== undefined
    )
  );
}

/** Legacy conversation fields; none may travel beside `trigger`. */
export const LEGACY_CONVERSATION_FIELDS = [
  'parent',
  'anchor',
  'replyTarget',
  'promptMessageId',
  'thread',
  'channel',
] as const satisfies readonly (keyof AgentContextPrompt)[];

// LEGACY renderer, from here through `renderConversation`. Remove once every
// caller sends `trigger`.

function messageNode(
  message: AgentContextMessage,
  promptMessageId: string | undefined
): FxpNode {
  return el(
    'message',
    [text(message.content)],
    present({
      id: message.id,
      author: message.author,
      author_id: message.senderId,
      at: message.postedAt,
      mentioned_you: message.id === promptMessageId ? 'true' : undefined,
    })
  );
}

function threadNode(
  thread: AgentContextThread,
  promptMessageId: string | undefined
): FxpNode {
  return el(
    'thread',
    [
      ...(thread.messagesOmitted
        ? [note('Some messages of this thread are not shown.')]
        : []),
      ...thread.messages.map((message) =>
        messageNode(message, promptMessageId)
      ),
    ],
    present({
      root: thread.rootId,
      messages_omitted: thread.messagesOmitted ? 'true' : undefined,
    })
  );
}

/**
 * Name the conversation a prompt came from, and that it came from there. A
 * prompt driven from the agent session view carries no parent, so a parent
 * is also the one signal that the reply is posted back into a thread nobody
 * is watching the session for - which changes how the agent should ask the
 * user anything.
 */
function describeOrigin(parent: AgentContextParent): string {
  const surface = match(parent.type)
    .with('channel', () => 'a channel thread')
    .with('document', () => 'a document comment thread')
    .with('initiative', () => 'a project comment thread')
    .with('crm_company', () => 'a CRM company comment thread')
    .with('crm_contact', () => 'a CRM contact comment thread')
    .with('call', () => 'a call chat thread')
    .exhaustive();
  return `This prompt was posted in ${surface}, not the agent session view. Your reply is posted back into that thread, and it is where the user will answer anything you ask.`;
}

function replyTargetNode(
  target: AgentContextReplyTarget,
  promptMessageId: string | undefined
): FxpNode {
  return match(target)
    .with({ kind: 'quote' }, (quote) =>
      el(
        'reply_target',
        [
          note(
            'The prompt quote-replies to this message. It is what the prompt is about.'
          ),
          quote.message
            ? messageNode(quote.message, promptMessageId)
            : el('preview', [text(quote.preview)]),
        ],
        { kind: 'quote', message: quote.messageId, thread: quote.threadId }
      )
    )
    .with({ kind: 'thread' }, ({ threadId }) =>
      el(
        'reply_target',
        [
          note(
            'The prompt was posted as a reply in the thread below. It is about that thread.'
          ),
        ],
        { kind: 'thread', thread: threadId }
      )
    )
    .with({ kind: 'none' }, () =>
      el(
        'reply_target',
        [
          note(
            'The prompt was posted at the top level of the channel and replies to no particular message.'
          ),
        ],
        { kind: 'none' }
      )
    )
    .exhaustive();
}

/**
 * What a comment mark covers: as the document reads now when it could be
 * resolved, beside the snapshot when an edit changed it, and the snapshot
 * alone when the live lookup failed or the text has since been removed.
 */
function markChildren(mark: MarkdownCommentAnchor): FxpNode[] {
  return match(mark)
    .with(
      { currentMarkedText: P.string },
      ({ currentMarkedText, surroundingText, markedText }) => [
        note(
          'marked_text is what the mark covers in the document now and surrounding_text the passage around it.'
        ),
        el('marked_text', [text(currentMarkedText)]),
        ...(surroundingText === undefined
          ? []
          : [el('surrounding_text', [text(surroundingText)])]),
        ...(markedText === undefined || markedText === currentMarkedText
          ? []
          : [el('marked_text_when_posted', [text(markedText)])]),
      ]
    )
    .with({ markedText: P.string }, ({ markedText }) => [
      note(
        'marked_text_when_posted is what the mark covered when the comment was posted; the document may have changed since.'
      ),
      el('marked_text_when_posted', [text(markedText)]),
    ])
    .otherwise(() => []);
}

/**
 * Name the document range a comment marks. The mark id identifies it, but
 * nothing the agent can read maps that id back onto text, so the text travels
 * with it. A PDF highlight carries its own text; a pin covers none, and says
 * so rather than leaving the agent to guess.
 */
function anchorNode(anchor: AgentContextAnchor): FxpNode {
  return match(anchor)
    .with({ type: 'spreadsheet' }, ({ sheetId, sheetName, range }) =>
      el(
        'anchor',
        [note('Use ReadSpreadsheet to read the live cells in this range.')],
        { type: 'spreadsheet', sheetId, sheetName, range }
      )
    )
    .with({ type: 'pdfPin' }, ({ anchorId }) =>
      el(
        'anchor',
        [
          note(
            'The comment is pinned to a point on a PDF page rather than to text, so it covers no words.'
          ),
        ],
        { type: 'pdf_pin', pin: anchorId }
      )
    )
    .with({ type: 'pdfHighlight' }, ({ anchorId, markedText }) =>
      el(
        'anchor',
        [
          markedText === undefined
            ? note(
                'The PDF highlight carries no text, so which words it covers is not known.'
              )
            : el('marked_text', [text(markedText)]),
        ],
        { type: 'pdf_highlight', highlight: anchorId }
      )
    )
    .with({ type: P.optional('markdown') }, (mark) =>
      el('anchor', markChildren(mark), { type: 'markdown', mark: mark.markId })
    )
    .exhaustive();
}

/**
 * Channel activity: background beside the prompt's own thread, or the
 * primary context for a top-level prompt. A lone top-level message is written
 * bare; anything with replies keeps its thread.
 */
function channelNode(
  channel: AgentContextThread[],
  besideThread: boolean,
  promptMessageId: string | undefined
): FxpNode {
  const children = channel.map((thread) =>
    match(thread)
      .with(
        {
          messagesOmitted: false,
          messages: [P.select({ id: thread.rootId })],
        },
        (only) => messageNode(only, promptMessageId)
      )
      .otherwise(() => threadNode(thread, promptMessageId))
  );
  return besideThread
    ? el('channel_background', [
        note(
          'Other recent messages in this channel, outside the thread above, oldest first. Background only: they are not what the prompt is about.'
        ),
        ...children,
      ])
    : el('channel_recent', [
        note(
          'Recent messages in this channel, grouped by thread, oldest first.'
        ),
        ...children,
      ]);
}

/**
 * Render the conversation a prompt was posted in, keeping its structure: the
 * prompt's own thread first and whole, the channel around it grouped by
 * thread and labeled as background, and the message the prompt answers named
 * outright. A flat history leaves the agent to guess which of several bugs
 * "please fix" means.
 */
function renderConversation(input: AgentContextPrompt): FxpNode | undefined {
  const channel = input.channel ?? [];
  const children: FxpNode[] = [
    ...(input.parent
      ? [el('origin', [text(describeOrigin(input.parent))])]
      : []),
    ...(input.replyTarget
      ? [replyTargetNode(input.replyTarget, input.promptMessageId)]
      : []),
    ...(input.anchor ? [anchorNode(input.anchor)] : []),
    ...(input.thread ? [threadNode(input.thread, input.promptMessageId)] : []),
    ...(channel.length > 0
      ? [
          channelNode(
            channel,
            input.thread !== undefined,
            input.promptMessageId
          ),
        ]
      : []),
  ];
  if (children.length === 0) return undefined;
  return el(
    'conversation',
    children,
    present({ type: input.parent?.type, id: input.parent?.id })
  );
}

// End of the LEGACY renderer.

/** Message bodies as the model should read them: names, not mention JSON. */
const readable = (markdown: string): string =>
  markdownToEmbeddingText(markdown);

function personAttributes(
  person: ContextPerson,
  prefix: string
): Record<string, string | undefined> {
  return {
    [prefix]: person.name,
    [`${prefix}_email`]: person.email,
    [`${prefix}_id`]: person.id,
  };
}

function personNode(tag: string, person: ContextPerson): FxpNode {
  return el(
    tag,
    [],
    present({ name: person.name, email: person.email, id: person.id })
  );
}

/** How a discussion relates to the session reading it. */
type DiscussionReading = {
  /** Attribute marking the message that called the agent. */
  marker: string;
  /** What the notes call that message. */
  subject: 'prompt' | 'triggering message';
  /** Whether the agent's reply is posted back into the discussion. */
  repliesHere: boolean;
  /** Where the reply goes, when it is not back into a thread. */
  origin?: string;
};

type MessageMarker = { attribute: string; messageId: string };

function attachmentNodes(
  attachments: ContextAttachment[] | undefined
): FxpNode[] {
  return (attachments ?? []).map((attachment) =>
    el(
      'attachment',
      [],
      present({
        type: attachment.entity_type,
        id: attachment.entity_id,
        url: attachment.url,
      })
    )
  );
}

function contextMessageNode(
  message: ContextMessage,
  marker: MessageMarker
): FxpNode {
  return el(
    'message',
    [text(readable(message.content)), ...attachmentNodes(message.attachments)],
    present({
      id: message.id,
      ...personAttributes(message.author, 'author'),
      at: message.posted_at,
      [marker.attribute]: message.id === marker.messageId ? 'true' : undefined,
    })
  );
}

function discussionHasAttachments(discussion: DiscussionContext): boolean {
  const quoted =
    discussion.reply_target.kind === 'quote'
      ? discussion.reply_target.message
      : undefined;
  const threads = [
    ...(discussion.thread ? [discussion.thread] : []),
    ...(discussion.channel ?? []),
  ];
  return (
    (quoted?.attachments?.length ?? 0) > 0 ||
    threads.some((thread) =>
      thread.messages.some((message) => (message.attachments?.length ?? 0) > 0)
    )
  );
}

function contextThreadNode(
  thread: ContextThread,
  marker: MessageMarker
): FxpNode {
  return el(
    'thread',
    [
      ...(thread.messages_omitted
        ? [note('Some messages of this thread are not shown.')]
        : []),
      ...thread.messages.map((message) => contextMessageNode(message, marker)),
    ],
    present({
      root: thread.root_id,
      messages_omitted: thread.messages_omitted ? 'true' : undefined,
    })
  );
}

function surfaceDescription(surface: DiscussionSurface): string {
  return match(surface)
    .with({ type: 'channel' }, () => 'a channel thread')
    .with({ type: 'document_comment' }, () => 'a document comment thread')
    .with({ type: 'project_comment' }, () => 'a project comment thread')
    .with({ type: 'crm_company_comment' }, () => 'a CRM company comment thread')
    .with({ type: 'crm_contact_comment' }, () => 'a CRM contact comment thread')
    .with({ type: 'call_chat' }, () => 'a call chat thread')
    .exhaustive();
}

/** Same building blocks as the legacy `anchorNode`, over the wire types. */
function commentAnchorNode(anchor: CommentAnchor): FxpNode {
  return match(anchor)
    .with({ type: 'spreadsheet' }, ({ sheet_id, sheet_name, range }) =>
      el(
        'anchor',
        [note('Use ReadSpreadsheet to read the live cells in this range.')],
        { type: 'spreadsheet', sheet_id, sheet_name, range }
      )
    )
    .with({ type: 'markdown_block' }, ({ block_id, block_type }) =>
      el(
        'anchor',
        [note(`a comment on the ${block_type ?? 'Markdown'} block`)],
        { type: 'markdown_block', block_id }
      )
    )
    .with({ type: 'pdf_pin' }, ({ anchor_id }) =>
      el(
        'anchor',
        [
          note(
            'The comment is pinned to a point on a PDF page rather than to text, so it covers no words.'
          ),
        ],
        { type: 'pdf_pin', pin: anchor_id }
      )
    )
    .with({ type: 'pdf_highlight' }, ({ anchor_id, marked_text }) =>
      el(
        'anchor',
        [
          marked_text === undefined
            ? note(
                'The PDF highlight carries no text, so which words it covers is not known.'
              )
            : el('marked_text', [text(marked_text)]),
        ],
        { type: 'pdf_highlight', highlight: anchor_id }
      )
    )
    .with({ type: 'mark' }, (mark) =>
      el('anchor', markPassageChildren(mark), {
        type: 'mark',
        mark: mark.mark_id,
      })
    )
    .exhaustive();
}

function markPassageChildren(
  mark: Extract<CommentAnchor, { type: 'mark' }>
): FxpNode[] {
  return match(mark)
    .with({ current: P.nonNullable }, ({ current, marked_text }) => [
      note(
        'marked_text is what the mark covers in the document now and surrounding_text the passage around it.'
      ),
      el('marked_text', [text(current.marked_text)]),
      el('surrounding_text', [text(current.surrounding_text)]),
      ...(marked_text === undefined || marked_text === current.marked_text
        ? []
        : [el('marked_text_when_posted', [text(marked_text)])]),
    ])
    .with({ marked_text: P.string }, ({ marked_text }) => [
      note(
        'marked_text_when_posted is what the mark covered when the comment was posted; the document may have changed since.'
      ),
      el('marked_text_when_posted', [text(marked_text)]),
    ])
    .otherwise(() => []);
}

/** Where a discussion lives, named; a document carries its comment anchor. */
function surfaceNode(surface: DiscussionSurface): FxpNode {
  return match(surface)
    .with({ type: 'channel' }, ({ id, name, channel_type }) =>
      el('channel', [], present({ id, name, type: channel_type }))
    )
    .with({ type: 'document_comment' }, ({ id, name, anchor }) =>
      el('document', anchor ? [commentAnchorNode(anchor)] : [], { id, name })
    )
    .with({ type: 'project_comment' }, ({ id, name }) =>
      el('project', [], { id, name })
    )
    .with({ type: 'crm_company_comment' }, ({ id, name }) =>
      el('crm_company', [], { id, name })
    )
    .with({ type: 'crm_contact_comment' }, ({ id, name }) =>
      el('crm_contact', [], { id, name })
    )
    .with({ type: 'call_chat' }, ({ id, title }) =>
      el('call', [], { id, title })
    )
    .exhaustive();
}

function contextReplyTargetNode(
  target: ReplyTarget,
  marker: MessageMarker,
  subject: DiscussionReading['subject']
): FxpNode {
  const Subject = `The ${subject}`;
  return match(target)
    .with({ kind: 'quote' }, (quote) =>
      el(
        'reply_target',
        [
          note(
            `${Subject} quote-replies to this message. It is what the ${subject} is about.`
          ),
          quote.message
            ? contextMessageNode(quote.message, marker)
            : el('preview', [text(readable(quote.preview))]),
        ],
        { kind: 'quote', message: quote.message_id, thread: quote.thread_id }
      )
    )
    .with({ kind: 'thread' }, ({ root_id }) =>
      el(
        'reply_target',
        [
          note(
            `${Subject} was posted as a reply in the thread below. It is about that thread.`
          ),
        ],
        { kind: 'thread', thread: root_id }
      )
    )
    .with({ kind: 'none' }, () =>
      el(
        'reply_target',
        [
          note(
            `${Subject} was posted at the top level of the channel and replies to no particular message.`
          ),
        ],
        { kind: 'none' }
      )
    )
    .exhaustive();
}

function contextChannelNode(
  channel: ContextThread[],
  besideThread: boolean,
  marker: MessageMarker,
  subject: DiscussionReading['subject']
): FxpNode {
  const children = channel.map((thread) =>
    match(thread)
      .with(
        {
          messages_omitted: false,
          messages: [P.select({ id: thread.root_id })],
        },
        (only) => contextMessageNode(only, marker)
      )
      .otherwise(() => contextThreadNode(thread, marker))
  );
  return besideThread
    ? el('channel_background', [
        note(
          `Other recent messages in this channel, outside the thread above, oldest first. Background only: they are not what the ${subject} is about.`
        ),
        ...children,
      ])
    : el('channel_recent', [
        note(
          'Recent messages in this channel, grouped by thread, oldest first.'
        ),
        ...children,
      ]);
}

/**
 * A discussion with its structure kept: where it lives, the message it
 * answers named outright, its own thread whole, and the channel around it
 * labeled as background.
 */
function discussionNode(
  discussion: DiscussionContext,
  reading: DiscussionReading
): FxpNode {
  const marker = {
    attribute: reading.marker,
    messageId: discussion.prompt_message_id,
  };
  const channel = discussion.channel ?? [];
  return el('discussion', [
    surfaceNode(discussion.surface),
    ...(reading.repliesHere
      ? [
          el('origin', [
            text(
              reading.origin ??
                `This ${reading.subject} was posted in ${surfaceDescription(discussion.surface)}, not the agent session view. Your reply is posted back into that thread, and it is where the user will answer anything you ask.`
            ),
          ]),
        ]
      : []),
    personNode('sender', discussion.sender),
    ...(discussion.agent_request
      ? [
          el(
            'agent_request',
            [personNode('on_behalf_of', discussion.agent_request.on_behalf_of)],
            { hops: String(discussion.agent_request.hops) }
          ),
        ]
      : []),
    contextReplyTargetNode(discussion.reply_target, marker, reading.subject),
    ...(discussionHasAttachments(discussion)
      ? [
          note(
            'Attachments are listed on each message and can be fetched by their url.'
          ),
        ]
      : []),
    ...(discussion.thread
      ? [contextThreadNode(discussion.thread, marker)]
      : []),
    ...(channel.length > 0
      ? [
          contextChannelNode(
            channel,
            discussion.thread !== undefined,
            marker,
            reading.subject
          ),
        ]
      : []),
  ]);
}

function emailNode(email: EmailSnapshot): FxpNode {
  return el('email', [el('body', [text(email.body)])], {
    thread: email.thread_id,
    subject: email.subject,
    from: email.from,
    to: email.to.join(', '),
    received_at: email.received_at,
  });
}

function taskNode(task: TaskSnapshot): FxpNode {
  const assignees = task.assignees ?? [];
  const description = readable(task.markdown);
  return el(
    'task',
    [
      ...(task.project
        ? [el('project', [], { id: task.project.id, name: task.project.name })]
        : []),
      ...(assignees.length > 0
        ? [
            el(
              'assignees',
              assignees.map((assignee) => personNode('assignee', assignee))
            ),
          ]
        : []),
      ...(description.trim() ? [el('description', [text(description)])] : []),
    ],
    present({
      id: task.id,
      title: task.title,
      status: task.status,
      priority: task.priority,
      start: task.start,
      due: task.due,
    })
  );
}

function documentNode(document: DocumentSnapshot): FxpNode {
  return el(
    'document',
    document.text === undefined ? [] : [text(readable(document.text))],
    { id: document.id, name: document.name, file_type: document.file_type }
  );
}

function transcriptNode(call: CallSnapshot): FxpNode {
  const lines = call.transcript ?? [];
  return el(
    'transcript',
    [
      note(
        lines.length === 0 && !call.transcript_omitted
          ? 'Nothing was transcribed.'
          : 'Speakers are named by audio track, so people sharing a device share a speaker.'
      ),
      ...lines.map((line) =>
        el('line', [text(line.text)], { speaker: line.speaker, at: line.at })
      ),
      ...(call.transcript_omitted
        ? [
            note(
              'The rest of the transcript is not shown. ReadCallRecord with this call id returns all of it.'
            ),
          ]
        : []),
    ],
    present({ omitted: call.transcript_omitted ? 'true' : undefined })
  );
}

function callStartedNode(call: CallStartedSnapshot): FxpNode {
  return el(
    'call',
    [
      personNode('started_by', call.started_by),
      el(
        'participants',
        call.participants.map((person) => personNode('participant', person))
      ),
    ],
    present({
      id: call.id,
      title: call.title,
      channel: call.channel_name,
      channel_id: call.channel_id,
      started_at: call.started_at,
    })
  );
}

function callNode(call: CallSnapshot): FxpNode {
  return el(
    'call',
    [
      el(
        'participants',
        call.participants.map((person) => personNode('participant', person))
      ),
      ...(call.summary === undefined
        ? []
        : [el('summary', [text(call.summary)])]),
      transcriptNode(call),
    ],
    present({
      id: call.id,
      title: call.title,
      channel: call.channel_name,
      channel_id: call.channel_id,
      started_at: call.started_at,
      ended_at: call.ended_at,
    })
  );
}

/**
 * Who an agent's message speaks for, so the reply goes to the agent that
 * asked rather than to a person who never wrote it.
 */
function agentRequestNote(discussion: DiscussionContext): string {
  const request = discussion.agent_request;
  if (!request) return '';
  const person = request.on_behalf_of.name;
  return ` ${discussion.sender.name} is another agent asking on behalf of ${person}; ${person} did not write this message. Address your reply to ${discussion.sender.name} in the discussion, where ${person} can read it too.`;
}

function mentionedNode(discussion: DiscussionContext): FxpNode {
  return el(
    'trigger',
    [
      note(
        `${discussion.sender.name} mentioned you, and that mention opened this session. Their message is the prompt.${agentRequestNote(discussion)}`
      ),
      discussionNode(discussion, {
        marker: 'mentioned_you',
        subject: 'prompt',
        repliesHere: true,
      }),
    ],
    { kind: 'mentioned' }
  );
}

function followUpNode({
  addressed_by,
  confidence,
  discussion,
}: FollowUpContext): FxpNode {
  const judged =
    confidence === undefined
      ? 'a model judged'
      : `a model judged, ${confidence}% confident,`;
  const { marker, explanation } = match(addressed_by)
    .with('mention', () => ({
      marker: 'mentioned_you',
      explanation: 'It mentions you.',
    }))
    .with('explicit_reply', () => ({
      marker: 'replied_to_you',
      explanation:
        'It quote-replies to one of your messages without mentioning you.',
    }))
    .with('inferred', () => ({
      marker: 'addressed_to_you',
      explanation: `It neither mentions you nor quote-replies to you: ${judged} from the discussion that it was meant for you. That judgment can be wrong, so if the message reads as meant for someone else, say so briefly instead of acting on it.`,
    }))
    .exhaustive();
  return el(
    'trigger',
    [
      note(
        `This session was already running when ${discussion.sender.name} posted this message in its discussion. ${explanation} The message is the prompt.${agentRequestNote(discussion)}`
      ),
      discussionNode(discussion, {
        marker,
        subject: 'prompt',
        repliesHere: true,
      }),
    ],
    present({
      kind: 'follow_up',
      addressed_by,
      confidence: confidence === undefined ? undefined : String(confidence),
    })
  );
}

function conversationNode(discussion: DiscussionContext): FxpNode {
  return el(
    'trigger',
    [
      note(
        `${discussion.sender.name} wrote to you in your private conversation with them. Their message is the prompt; the conversation before it is this session's history.`
      ),
      discussionNode(discussion, {
        marker: 'wrote_to_you',
        subject: 'prompt',
        repliesHere: true,
        origin:
          'This prompt was posted in your private conversation with the user, not the agent session view. They read it as you work: your reply is posted there, and a question you ask with AskUser or a draft you open for review appears there for them to answer.',
      }),
    ],
    { kind: 'conversation' }
  );
}

function taskAssignedNode(context: TaskAssignedContext): FxpNode {
  const assigner = context.assigned_by.name;
  return el(
    'trigger',
    [
      note(
        `${assigner} assigned you this task. Your replies are posted to your own discussion on the task, where ${assigner} and others on the task read them.`
      ),
      el(
        'assigned',
        [],
        present({
          ...personAttributes(context.assigned_by, 'by'),
          at: context.assigned_at,
        })
      ),
      taskNode(context.task),
    ],
    { kind: 'task_assigned', discussion: context.discussion_id }
  );
}

function requestedNode(context: RequestedContext): FxpNode {
  return el(
    'trigger',
    [
      note(
        `${context.requested_by.name} opened this session from the composer. Their prompt follows.`
      ),
      el(
        'requested',
        [],
        present({
          ...personAttributes(context.requested_by, 'by'),
          at: context.requested_at,
          repo: context.repo_url,
        })
      ),
    ],
    { kind: 'requested' }
  );
}

function dispatchedNode(context: DispatchedContext): FxpNode {
  return el(
    'trigger',
    [
      note(
        `Another agent handed you this task on behalf of ${context.dispatched_by.name}. The prompt is the task it handed over.`
      ),
      el(
        'dispatched',
        [],
        present({
          ...personAttributes(context.dispatched_by, 'by'),
          at: context.dispatched_at,
          from_bot: context.from_bot ?? undefined,
          from_session: context.from_session,
          repo: context.repo_url,
        })
      ),
    ],
    { kind: 'dispatched' }
  );
}

const routineDiscussion: DiscussionReading = {
  marker: 'fired_routine',
  subject: 'triggering message',
  repliesHere: false,
};

function routineEventChildren(event: RoutineEvent): FxpNode[] {
  return match(event)
    .with(
      { event: P.union('document_created', 'document_updated') },
      ({ document }) => [documentNode(document)]
    )
    .with({ event: 'document_deleted' }, ({ id, name }) => [
      el('document', [], { id, name }),
    ])
    .with({ event: 'task_created' }, ({ task }) => [taskNode(task)])
    .with({ event: 'task_status_changed' }, ({ task, pull_request }) => [
      el(
        'change',
        [],
        present({
          property: 'status',
          to: task.status,
          pull_request: pull_request?.url,
          by: pull_request?.github_login,
        })
      ),
      taskNode(task),
    ])
    .with({ event: 'task_priority_changed' }, ({ task }) => [
      el('change', [], present({ property: 'priority', to: task.priority })),
      taskNode(task),
    ])
    .with({ event: 'task_property_changed' }, ({ task }) => [
      el('change', [
        note(
          "One of the task's properties changed; which one is not recorded."
        ),
      ]),
      taskNode(task),
    ])
    .with({ event: 'task_due' }, ({ task }) => [
      el('arrived', [], { date: 'due' }),
      taskNode(task),
    ])
    .with({ event: 'task_starting' }, ({ task }) => [
      el('arrived', [], { date: 'start' }),
      taskNode(task),
    ])
    .with({ event: 'email_received' }, ({ email }) => [emailNode(email)])
    .with({ event: 'email_labeled' }, ({ email, labels }) => [
      el(
        'labels',
        labels.map((label) => el('label', [text(label)]))
      ),
      emailNode(email),
    ])
    .with({ event: 'channel_created' }, ({ id, name }) => [
      el('channel', [], present({ id, name })),
    ])
    .with(
      {
        event: P.union(
          'channel_message_posted',
          'channel_mentioned',
          'channel_message_patched'
        ),
      },
      ({ discussion }) => [discussionNode(discussion, routineDiscussion)]
    )
    .with(
      { event: 'channel_message_attachment_created' },
      ({ discussion, entity_type, entity_id }) => [
        el('attachment', [], { entity_type, entity_id }),
        discussionNode(discussion, routineDiscussion),
      ]
    )
    .with({ event: 'call_started' }, ({ call }) => [callStartedNode(call)])
    .with({ event: 'call_ended' }, ({ call }) => [callNode(call)])
    .with({ event: 'github' }, ({ delivery }) => [
      el(
        'github',
        [
          delivery.payload === undefined
            ? note(
                'The payload was too large to carry; read the details from GitHub.'
              )
            : el('payload', [text(JSON.stringify(delivery.payload))]),
        ],
        present({
          event: delivery.event,
          action: delivery.action,
          repository: delivery.repository,
          sender: delivery.sender,
        })
      ),
    ])
    .exhaustive();
}

function routineFiringNodes(firing: RoutineFiring): FxpNode[] {
  return match(firing)
    .with({ type: 'scheduled' }, ({ scheduled_for, schedule }) => [
      el(
        'scheduled',
        [note('The routine ran because its schedule came due.')],
        {
          for: scheduled_for,
          schedule,
        }
      ),
    ])
    .with({ type: 'manual' }, ({ requested_at }) => [
      el('manual', [note("The routine's owner started this run by hand.")], {
        requested_at,
      }),
    ])
    .with({ type: 'event' }, ({ event, conditions }) => [
      el('event', routineEventChildren(event), { type: event.event }),
      ...(conditions === undefined || conditions.length === 0
        ? []
        : [
            el('conditions', [
              note('The event answered yes to at least one of these.'),
              ...conditions.map((condition) =>
                el('condition', [text(condition)])
              ),
            ]),
          ]),
    ])
    .exhaustive();
}

function routineTriggerNode(trigger: RoutineTrigger): FxpNode {
  return match(trigger)
    .with({ type: 'schedule' }, ({ cron, timezone }) =>
      el('schedule', [], { cron, timezone })
    )
    .with({ type: 'once' }, ({ at }) => el('once', [], { at }))
    .with(
      { type: 'events' },
      ({ events, entity_ids, github, payload_match, condition }) =>
        el(
          'events',
          [
            ...(github === undefined
              ? []
              : [
                  el(
                    'github',
                    [],
                    present({
                      events: github.events?.join(', '),
                      actions: github.actions?.join(', '),
                      repositories: github.repositories?.join(', '),
                      bots: github.include_bots ? 'included' : 'ignored',
                    })
                  ),
                ]),
            ...(payload_match ?? []).map((test) => el('match', [text(test)])),
            ...(condition === undefined
              ? []
              : [el('condition', [text(condition)])]),
          ],
          present({
            names: events.join(', '),
            only: entity_ids?.join(', '),
          })
        )
    )
    .exhaustive();
}

function routineNode(context: RoutineContext): FxpNode {
  return el(
    'trigger',
    [
      note(
        `The routine ${context.name}, owned by ${context.owner.name}, fired. The prompt is what the routine asks you to do.`
      ),
      el(
        'routine',
        [],
        present({
          id: context.routine_id,
          name: context.name,
          ...personAttributes(context.owner, 'owner'),
        })
      ),
      el('instructions', [text(context.instructions)]),
      el('triggers', context.triggers.map(routineTriggerNode)),
      ...routineFiringNodes(context.firing),
    ],
    { kind: 'routine' }
  );
}

/** Why the agent was called, one renderer per kind. */
function triggerNode(trigger: TriggerContext): FxpNode {
  return match(trigger)
    .with({ kind: 'mentioned' }, mentionedNode)
    .with({ kind: 'follow_up' }, followUpNode)
    .with({ kind: 'conversation' }, conversationNode)
    .with({ kind: 'task_assigned' }, taskAssignedNode)
    .with({ kind: 'requested' }, requestedNode)
    .with({ kind: 'dispatched' }, dispatchedNode)
    .with({ kind: 'routine' }, routineNode)
    .exhaustive();
}

/**
 * Tell the agent who it is. Nothing else in its prompt names it, so without
 * this it cannot tell a message calling it by name from one calling someone
 * else.
 */
function agentNode(agent: AgentContextAgent): FxpNode {
  return el(
    'you',
    [
      note(
        `You are ${agent.name}, an agent in Macro. People address you as ${agent.name} or @${agent.handle}. A message that names another person or agent is meant for them, not you.`
      ),
    ],
    { name: agent.name, handle: agent.handle, id: agent.id }
  );
}

/**
 * Name who the session acts for and who is asking. The agent runs with the
 * owner's access, so a prompt from anyone else must not be able to spend it
 * on things only the owner should see or do.
 */
function sessionNode(
  owner: AgentContextPerson,
  sender: AgentContextPerson | undefined
): FxpNode {
  const isOwner = sender?.id === owner.id;
  const prompter = sender?.name ?? 'A bot acting for nobody';
  const policy = `${prompter} sent this prompt. ${owner.name} owns this session. Choose acting_as explicitly on each tool that accepts it. Prefer requester: this uses the access and connected apps of the person who sent this prompt, without an extra account approval. Choose owner only when the request calls for ${owner.name}'s access; when someone else prompted this turn, those calls wait for ${owner.name}'s approval. Public web lookups need no account selection. A bot or system event with no authenticated acting user has no requester account. If the selected account lacks a connection, offer the connect action returned by the tool; never silently switch accounts. Do not repeat private information from another person's earlier tool results. If a call is declined or not approved, say so and do not try another way to perform it. Existing email/calendar draft confirmations still apply.`;
  return el(
    'session',
    [
      el(
        'prompted_by',
        [],
        present({
          name: sender?.name,
          id: sender?.id,
          is_owner: isOwner ? 'true' : 'false',
        })
      ),
      note(policy),
    ],
    { owner: owner.name, owner_id: owner.id }
  );
}

/**
 * Now, in the user's time zone. Models do not know the date, and a date chip
 * written as UTC midnight reads as the previous day west of Greenwich.
 */
function currentTimeNode(time: AgentContextCurrentTime): FxpNode {
  const today = time.iso.slice(0, 10);
  const zone = time.timeZone
    ? `in ${time.timeZone}, the time zone of the primary calendar of the user`
    : 'in UTC, because the time zone of the user is unknown (no connected calendar)';
  return el(
    'current_time',
    [
      text(time.local),
      note(
        `The time this prompt was sent, ${zone}. Today is the date above; resolve today, yesterday, this week and other relative dates from it, never from a guess or a web search. A date chip for a whole day takes the local calendar date alone as its date, ${today} for today; a chip with a clock time takes a full ISO timestamp with this UTC offset.`
      ),
    ],
    { iso: time.iso, time_zone: time.timeZone ?? 'UTC' }
  );
}

/** Legacy conversation fields the input sets. */
export function legacyConversationFieldsIn(
  input: Partial<Record<(typeof LEGACY_CONVERSATION_FIELDS)[number], unknown>>
): (typeof LEGACY_CONVERSATION_FIELDS)[number][] {
  return LEGACY_CONVERSATION_FIELDS.filter(
    (field) => input[field] !== undefined
  );
}

function renderContext(input: AgentContextPrompt): string | undefined {
  const body = input.trigger
    ? triggerNode(input.trigger)
    : renderConversation(input);
  const nodes = [
    ...(input.agent ? [agentNode(input.agent)] : []),
    ...(input.owner ? [sessionNode(input.owner, input.sender)] : []),
    ...(input.currentTime ? [currentTimeNode(input.currentTime)] : []),
    ...(body ? [body] : []),
  ];
  if (nodes.length === 0) return undefined;
  // The builder opens with a newline when formatting.
  return buildXml(nodes).trimStart();
}

function renderInstructions(
  instructions: string | undefined
): string | undefined {
  const trimmed = instructions?.trim();
  if (!trimmed) return undefined;
  return buildXml([el('instructions', [text(trimmed)])]).trimStart();
}

function escapeAgentContextTags(markdown: string): string {
  // No user-authored entity may decode into reserved syntax during import.
  return markdown
    .replace(/&/g, '&amp;')
    .replace(/<m-agent-context>/g, '&amp;lt;m-agent-context>')
    .replace(/<\/m-agent-context>/g, '&amp;lt;/m-agent-context>');
}

/**
 * Prefix a prompt with a private AgentContext node holding the conversation
 * it came from. The internal markdown transformer owns envelope encoding.
 */
export function composeAgentContextPrompt(input: AgentContextPrompt): string {
  const legacy = legacyConversationFieldsIn(input);
  if (input.trigger && legacy.length > 0) {
    throw new Error(
      `trigger cannot be combined with legacy conversation fields: ${legacy.join(', ')}`
    );
  }

  const editor = createHeadlessEditor({
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
  });

  editor.update(
    () => {
      $convertFromMarkdownString(
        escapeAgentContextTags(input.promptMarkdown),
        ALL_TRANSFORMERS
      );
    },
    { discrete: true }
  );

  editor.update(
    () => {
      const sections = [
        renderInstructions(input.instructions),
        renderContext(input),
      ].filter((section) => section !== undefined);
      if (sections.length === 0) return;

      const context = $createAgentContextNode({
        version: 1,
        text: sections.join('\n'),
      });
      const firstChild = $getRoot().getFirstChild();
      if (firstChild) firstChild.insertBefore(context);
      else $getRoot().append(context);
    },
    { discrete: true }
  );

  return editor
    .getEditorState()
    .read(() => $convertToMarkdownString(ALL_TRANSFORMERS));
}

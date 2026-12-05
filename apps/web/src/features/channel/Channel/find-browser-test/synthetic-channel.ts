/**
 * A synthetic channel of 200,000 messages (dataset D2 of the find test plan)
 * and the services find reads it through: the timeline, threads and
 * `/search/channel`, paged as the real ones are. Every request is counted, so
 * the tests assert on what find asks for, not only on what it shows.
 *
 * Messages are numbered from 0 (the newest) back two minutes apart. A root
 * whose number is a multiple of 20 has two replies (5% of roots). Words that
 * give each density of dataset D3:
 * - `alpha` in every message (dense);
 * - `commonK` in every 33rd message, from `K` on (3%, a term per run);
 * - `beta` in every 33rd message (3%);
 * - `burst000`..`burst099` in every 33rd (3%, eight letters, a term per run);
 * - `delta` in every 1,000th (200 matches, four pages);
 * - `gamma` in every 10,000th (rare: 20 matches);
 * - `omega` only in message 131,400, six months back;
 * - `slowterm` in every 33rd, answered after 3 s (for Escape mid-request);
 * - `replyword` in every reply;
 * - nothing has `zzzz`.
 * Every 50th message mentions the document "Quarterly roadmap", and every
 * 40th mentions Grace Hopper; senders take turns among four members.
 */

export const CHANNEL_ID = '00000000-0000-7000-8000-00000000f1d0';
export const VIEWER = 'macro|ada.lovelace@example.com';
export const MEMBERS = [
  'macro|ada.lovelace@example.com',
  'macro|grace.hopper@example.com',
  'macro|alan.turing@example.com',
  'macro|edsger.dijkstra@example.com',
];
export const MESSAGES = 200_000;
export const SIX_MONTHS_BACK = 131_400;
export const SEARCH_PAGE = 50;
const DOCUMENT_ID = '00000000-0000-7000-8000-0000000d0c01';
const NOW = Date.parse('2026-12-04T12:00:00Z');
const STEP_MS = 2 * 60_000;
const REPLIES = 2;

const hex = (value: number, width: number) =>
  value.toString(16).padStart(width, '0');

/** A time-ordered (UUIDv7-shaped) id: its timestamp first, then its number. */
function messageId(index: number, reply = 0): string {
  const time = hex(messageTime(index, reply), 12);
  return `${time.slice(0, 8)}-${time.slice(8, 12)}-7${hex(reply, 3)}-8000-${hex(index, 12)}`;
}

function messageTime(index: number, reply = 0): number {
  return NOW - index * STEP_MS + reply * 1000;
}

/** The message number and reply an id names. */
function parseId(id: string): { index: number; reply: number } | undefined {
  const parts = id.split('-');
  if (parts.length !== 5) return undefined;
  const index = Number.parseInt(parts[4], 16);
  const reply = Number.parseInt(parts[2].slice(1), 16);
  if (!Number.isFinite(index) || index < 0 || index >= MESSAGES)
    return undefined;
  return { index, reply };
}

const hasReplies = (index: number) => index % 20 === 0;

/** A word per fast-typing run (`burst000`..`burst099`), all in the same 3%. */
const BURSTS = Array.from(
  { length: 100 },
  (_, k) => `burst${String(k).padStart(3, '0')}`
);

function words(index: number, reply: number): string[] {
  const list = ['alpha', `message ${index}${reply ? ` reply ${reply}` : ''}`];
  // Replies carry their own word; the densities below count roots.
  if (reply) return [...list, 'replyword'];
  if (index % 33 === 0) list.push('beta', 'slowterm');
  if (index % 33 === 5) list.push(...BURSTS);
  for (let k = 0; k < 33; k++) if (index % 33 === k) list.push(`common${k}`);
  if (index % 1000 === 500) list.push('delta');
  if (index % 10_000 === 5000) list.push('gamma');
  if (index === SIX_MONTHS_BACK) list.push('omega');
  return list;
}

const mentionsRoadmap = (index: number, reply: number) =>
  reply === 0 && index % 50 === 7;
const mentionsGrace = (index: number, reply: number) =>
  reply === 0 && index % 40 === 3;
const senderOf = (index: number, reply: number) =>
  MEMBERS[(index + reply) % MEMBERS.length];

/** The message's Markdown, as the timeline sends it. */
function content(index: number, reply: number): string {
  let text = words(index, reply).join(' ');
  if (mentionsRoadmap(index, reply))
    text += ` see <m-document-mention>${JSON.stringify({ documentId: DOCUMENT_ID, documentName: 'Quarterly roadmap', blockName: 'md' })}</m-document-mention>`;
  if (mentionsGrace(index, reply))
    text += ` cc <m-user-mention>${JSON.stringify({ userId: MEMBERS[1], displayName: 'Grace Hopper' })}</m-user-mention>`;
  return text;
}

/** The text the search index holds for it: a user mention is their email. */
function indexedText(index: number, reply: number): string {
  let text = words(index, reply).join(' ');
  if (mentionsRoadmap(index, reply)) text += ' see Quarterly roadmap';
  if (mentionsGrace(index, reply)) text += ' cc grace.hopper@example.com';
  return text.toLowerCase();
}

function mentionKeys(index: number, reply: number): string[] {
  const keys: string[] = [];
  if (mentionsRoadmap(index, reply)) keys.push(`document:${DOCUMENT_ID}`);
  if (mentionsGrace(index, reply)) keys.push(`user:${MEMBERS[1]}`);
  return keys;
}

function message(index: number, reply = 0) {
  const created = new Date(messageTime(index, reply)).toISOString();
  const mentions = [];
  if (mentionsRoadmap(index, reply))
    mentions.push({ entity_type: 'document', entity_id: DOCUMENT_ID });
  if (mentionsGrace(index, reply))
    mentions.push({ entity_type: 'user', entity_id: MEMBERS[1] });
  return {
    id: messageId(index, reply),
    parent: { type: 'channel', id: CHANNEL_ID },
    thread_id: reply ? messageId(index) : null,
    kind: 'message',
    sender_id: senderOf(index, reply),
    mentions,
    content: content(index, reply),
    created_at: created,
    updated_at: created,
    attachments: [],
    reactions: [],
  };
}

function replies(index: number) {
  if (!hasReplies(index)) return [];
  return Array.from({ length: REPLIES }, (_, k) => message(index, k + 1));
}

function listItem(index: number) {
  const root = message(index);
  const thread = replies(index);
  return {
    ...root,
    state: {
      root_id: root.id,
      user_id: root.sender_id,
      resolved: false,
      anchor: null,
      created_at: root.created_at,
      updated_at: root.created_at,
    },
    thread: {
      reply_count: thread.length,
      latest_reply_at: thread.at(-1)?.created_at ?? null,
      preview: thread.slice(-3),
    },
  };
}

const cursorOf = (index: number) => ({
  created_at: new Date(messageTime(index)).toISOString(),
  id: messageId(index),
});

type TimelineSelection = {
  limit?: number;
  cursor?: { id: string } | null;
  direction?: 'older' | 'newer';
  around?: string | null;
};

/** A timeline page, newest first, as `/timeline` answers a selection. */
export function timelinePage(selection: TimelineSelection) {
  const limit = selection.limit ?? 50;
  let start: number;
  let end: number;
  if (selection.cursor?.id) {
    const at = parseId(selection.cursor.id)?.index ?? 0;
    if (selection.direction === 'newer') {
      end = at;
      start = Math.max(0, at - limit);
    } else {
      start = at + 1;
      end = Math.min(MESSAGES, start + limit);
    }
  } else if (selection.around) {
    const at = parseId(selection.around)?.index ?? 0;
    start = Math.max(0, at - Math.floor(limit / 2));
    end = Math.min(MESSAGES, start + limit);
  } else {
    start = 0;
    end = Math.min(MESSAGES, limit);
  }
  const entries = [];
  for (let index = start; index < end; index++)
    entries.push({ type: 'message', message: listItem(index) });
  return {
    entries,
    next_cursor: end < MESSAGES ? cursorOf(end - 1) : null,
    previous_cursor: start > 0 ? cursorOf(start) : null,
  };
}

/** A thread, as `/threads/:id` answers it. */
export function threadOf(id: string) {
  const parsed = parseId(id);
  if (!parsed) return undefined;
  const root = listItem(parsed.index);
  const { state, thread: _thread, ...rootMessage } = root;
  return { root: rootMessage, state, replies: replies(parsed.index) };
}

type SearchBody = {
  query?: string;
  match_type?: string;
  sender_ids?: string[];
  mentions?: string[];
};

const matchCache = new Map<string, { index: number; reply: number }[]>();

const escapeRegExp = (text: string) =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Every message the search matches, in its thread order. */
function searchMatches(body: SearchBody) {
  const key = JSON.stringify([
    body.query ?? '',
    body.sender_ids ?? [],
    body.mentions ?? [],
  ]);
  const cached = matchCache.get(key);
  if (cached) return cached;
  const words = (body.query ?? '').trim().toLowerCase();
  const pattern = words
    ? new RegExp(
        `(?<![a-z0-9])${words.split(/\s+/).map(escapeRegExp).join('\\s+')}`
      )
    : undefined;
  const senders = (body.sender_ids ?? []).map((id) => id.toLowerCase());
  const mentions = body.mentions ?? [];
  const matches = (index: number, reply: number) =>
    (!pattern || pattern.test(indexedText(index, reply))) &&
    (senders.length === 0 || senders.includes(senderOf(index, reply))) &&
    (mentions.length === 0 ||
      mentionKeys(index, reply).some((key) => mentions.includes(key)));
  const found: { index: number; reply: number }[] = [];
  for (let index = 0; index < MESSAGES; index++) {
    // Thread order: a thread's newest message first, its root last.
    if (hasReplies(index))
      for (let reply = REPLIES; reply >= 1; reply--)
        if (matches(index, reply)) found.push({ index, reply });
    if (matches(index, 0)) found.push({ index, reply: 0 });
  }
  matchCache.set(key, found);
  return found;
}

/** A page of `/search/channel`, with the exact total the endpoint gives. */
export function searchPage(body: SearchBody, cursor: string | null) {
  const all = searchMatches(body);
  const offset = cursor ? Number(atob(cursor)) : 0;
  const page = all.slice(offset, offset + SEARCH_PAGE);
  const next = offset + SEARCH_PAGE;
  return {
    results: page.length
      ? [
          {
            id: CHANNEL_ID,
            owner_id: null,
            channel_type: 'team',
            channel_id: CHANNEL_ID,
            metadata: null,
            channel_message_search_results: page.map(({ index, reply }) => ({
              message_id: messageId(index, reply),
              thread_id: reply ? messageId(index) : messageId(index),
              sender_id: senderOf(index, reply),
              created_at: new Date(messageTime(index, reply)).toISOString(),
              updated_at: new Date(messageTime(index, reply)).toISOString(),
              deleted_at: null,
              highlight: { content: [indexedText(index, reply)] },
            })),
          },
        ]
      : [],
    next_cursor: next < all.length ? btoa(String(next)) : null,
    total_count: all.length,
  };
}

/** Which of find's searches a request is: words, senders or mentions. */
export function searchLeg(body: SearchBody): 'words' | 'senders' | 'mentions' {
  if (body.mentions?.length) return 'mentions';
  if (body.query?.trim()) return 'words';
  return 'senders';
}

/** An id newer than every message here, as a message arriving now has. */
export function newerMessageId(seconds: number): string {
  const time = hex(NOW + seconds * 1000, 12);
  return `${time.slice(0, 8)}-${time.slice(8, 12)}-7000-8000-${hex(MESSAGES + seconds, 12)}`;
}

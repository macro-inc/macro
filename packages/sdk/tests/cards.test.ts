import { describe, expect, test } from 'bun:test';
import { AgentSession } from '../src/entities/agent-sessions/agent-session';
import { CalendarEvent } from '../src/entities/calendar/event';
import { Channel } from '../src/entities/channels/channel';
import { Message } from '../src/entities/channels/message';
import { EmailThread } from '../src/entities/email/thread';
import {
  GithubPullRequest,
  pullRequestCard,
} from '../src/entities/github-pull-requests/pull-request';
import { Task } from '../src/entities/tasks/task';
import { card, dateChip, msg } from '../src/macro';
import type { MacroClient } from '../src/utils/client';

/** A client nothing may call: chips and cards are built without a fetch. */
const client = new Proxy({} as MacroClient, {
  get() {
    throw new Error('a chip or card must not fetch');
  },
});

const payload = (content: string, tag: string): unknown => {
  const found = content.match(new RegExp(`<${tag}>(.*?)</${tag}>`));
  return found === null ? undefined : JSON.parse(found[1] ?? '');
};

describe('cards and chips in a message', () => {
  test('an email thread is a card and a chip, and never a mention the channel would be shared', () => {
    const thread = EmailThread.byId(client, 'thread-1');
    const body = msg`Found it:${card(thread)}Same as ${thread}`;
    // A card is a block of its own: the text around it stays its own paragraphs.
    expect(body.content.startsWith('Found it:\n\n<m-document-card>')).toBe(
      true,
    );
    expect(body.content).toContain('</m-document-card>\n\nSame as ');
    expect(payload(body.content, 'm-document-card')).toEqual({
      documentId: 'thread-1',
      documentName: '',
      blockName: 'email',
    });
    expect(payload(body.content, 'm-document-mention')).toEqual({
      documentId: 'thread-1',
      documentName: '',
      blockName: 'email',
      blockParams: {},
    });
    expect(body.mentions).toEqual([]);
  });

  test('an event, a task and an agent session carry their mention once, card or chip', () => {
    const event = CalendarEvent.byId(client, 'event-1');
    const task = Task.byId(client, 'task-1');
    const session = AgentSession.byId(client, 'session-1');
    const body = msg`${card(event)} ${event} ${card(task)} ${task} ${card(session)} ${session}`;
    const block = (tag: string) => `\n\n${tag}\n\n`;
    expect(body.content).toBe(
      [
        block(
          '<m-document-card>{"documentId":"event-1","documentName":"","blockName":"calendar"}</m-document-card>',
        ),
        '<m-document-mention>{"documentId":"event-1","documentName":"","blockName":"calendar","blockParams":{}}</m-document-mention>',
        block(
          '<m-document-card>{"documentId":"task-1","documentName":"","blockName":"task"}</m-document-card>',
        ),
        '<m-document-mention>{"documentId":"task-1","documentName":"","blockName":"task","blockParams":{}}</m-document-mention>',
        block(
          '<m-document-card>{"documentId":"session-1","documentName":"","blockName":"agent"}</m-document-card>',
        ),
        '<m-agent-session-mention>{"id":"session-1","label":""}</m-agent-session-mention>',
      ].join(' '),
    );
    expect(body.mentions).toEqual([
      { entity_type: 'calendar_event', entity_id: 'event-1' },
      { entity_type: 'document', entity_id: 'task-1' },
      { entity_type: 'agent_session', entity_id: 'session-1' },
    ]);
  });

  test('a pull request is a card by its URL and a chip by its id, with no mention', () => {
    const url = 'https://github.com/acme/app/pull/7';
    const body = msg`${card(pullRequestCard(url))} ${GithubPullRequest.byId(client, 'pr-1')}`;
    expect(payload(body.content, 'm-document-card')).toEqual({
      documentId: url,
      documentName: '',
      blockName: 'pr',
      blockParams: { url },
    });
    expect(payload(body.content, 'm-pr-mention')).toEqual({
      id: 'pr-1',
      label: '',
    });
    expect(body.mentions).toEqual([]);
  });

  test('a pull request by URL is a card whether or not it is wrapped in card()', () => {
    const url = 'https://github.com/acme/app/pull/7';
    expect(msg`${pullRequestCard(url)}`.content).toBe(
      msg`${card(pullRequestCard(url))}`.content,
    );
  });

  test("a pull request's card needs its URL loaded, and says how", () => {
    expect(() => GithubPullRequest.byId(client, 'pr-1').toCard()).toThrow(
      'await pr.url()',
    );
  });

  test('a channel, one of its messages and a date are chips', () => {
    const body = msg`In ${Channel.byId(client, 'c-1')} (${Message.byId(client, 'c-1', 'm-1')}) on ${dateChip('2025-12-01', 'Mon, Dec 1')}`;
    expect(body.content).toBe(
      'In <m-document-mention>{"documentId":"c-1","documentName":"","blockName":"channel","blockParams":{}}</m-document-mention> (<m-document-mention>{"documentId":"c-1","documentName":"","blockName":"channel","blockParams":{"channel_message_id":"m-1"}}</m-document-mention>) on <m-date-mention>{"date":"2025-12-01","displayFormat":"Mon, Dec 1"}</m-date-mention>',
    );
    expect(body.mentions).toEqual([
      { entity_type: 'channel', entity_id: 'c-1' },
    ]);
  });
});

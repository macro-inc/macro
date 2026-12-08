import { MACRO_AGENT_PRINCIPAL_ID } from '@core/constant/macroAgent';
import {
  MACRO_CODER_NAME,
  MACRO_CODER_PRINCIPAL_ID,
} from '@core/constant/macroCoder';
import type { MessageContext } from '@queries/preview/types';
import { describe, expect, it } from 'vitest';
import {
  hasPreviewAuthor,
  resolveBotMessageName,
  resolveBotOwnerName,
  resolvePreviewAuthor,
} from './preview-author';

const BOT_UUID = '00000000-0000-4000-8000-000000000001';
const TEAM_UUID = '00000000-0000-4000-8000-000000000002';

function messageContext(
  overrides: Partial<MessageContext> = {}
): MessageContext {
  return {
    id: 'msg-1',
    parent: { type: 'channel', id: 'channel-1' },
    sender_id: `bot|${BOT_UUID}`,
    sender: { type: 'bot', id: BOT_UUID, name: 'Codex Bot' },
    content: 'hello',
    created_at: '2026-12-07T19:16:29.000Z',
    updated_at: '2026-12-07T19:16:29.000Z',
    mentions: [],
    attachments: [],
    reactions: [],
    ...overrides,
  };
}

const names: Record<string, string> = {
  'macro|ada@example.com': 'Ada Lovelace',
};
const resolveUser = (id: string) => names[id] ?? '';

describe('resolvePreviewAuthor', () => {
  it('routes team-bot channel messages to live bot resolution instead of raw bot UUIDs', () => {
    const message = messageContext();

    expect(
      resolvePreviewAuthor({ messageContext: message }, resolveUser)
    ).toEqual({
      kind: 'bot_message',
      message,
    });
  });

  it('uses triggered_via when a bot posted on behalf of an MCP client', () => {
    const message = messageContext({
      sender: {
        type: 'bot',
        id: BOT_UUID,
        name: 'Codex Bot',
        triggered_via: 'Claude Code',
      },
    });

    expect(
      resolvePreviewAuthor({ messageContext: message }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: 'Claude Code',
    });

    const unnormalized = messageContext({
      sender: undefined,
      triggered_via: 'Claude Code',
    });

    expect(
      resolvePreviewAuthor({ messageContext: unnormalized }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: 'Claude Code',
    });

    const blankTriggeredVia = messageContext({
      sender: {
        type: 'bot',
        id: BOT_UUID,
        name: 'Codex Bot',
        triggered_via: '   ',
      },
    });

    expect(
      resolvePreviewAuthor({ messageContext: blankTriggeredVia }, resolveUser)
    ).toEqual({
      kind: 'bot_message',
      message: blankTriggeredVia,
    });
  });

  it('resolves first-party bot messages and owners directly without a profile query', () => {
    const firstPartyMessage = messageContext({
      sender_id: MACRO_CODER_PRINCIPAL_ID,
      sender: undefined,
    });

    expect(
      resolvePreviewAuthor({ messageContext: firstPartyMessage }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: MACRO_CODER_NAME,
    });

    expect(
      resolvePreviewAuthor({ owner: MACRO_AGENT_PRINCIPAL_ID }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: 'Macro',
    });
  });

  it('never leaks a malformed bot principal in either message context or owner', () => {
    const malformedMessage = messageContext({
      sender_id: 'bot|not-a-uuid',
      sender: undefined,
    });

    expect(
      resolvePreviewAuthor({ messageContext: malformedMessage }, resolveUser)
    ).toEqual({
      kind: 'bot_fallback',
    });

    expect(
      resolvePreviewAuthor({ owner: 'bot|not-a-uuid' }, resolveUser)
    ).toEqual({
      kind: 'bot_fallback',
    });
  });

  it('prefers guest and imported message authors over raw sender ids', () => {
    expect(
      resolvePreviewAuthor(
        {
          messageContext: messageContext({
            sender_id: 'guest|visitor-1',
            sender: undefined,
            guest_name: '  Sam  ',
          }),
        },
        resolveUser
      )
    ).toEqual({ kind: 'guest', name: 'Sam' });

    expect(
      resolvePreviewAuthor(
        {
          messageContext: messageContext({
            sender_id: 'guest|visitor-1',
            sender: undefined,
            guest_name: '   ',
          }),
        },
        resolveUser
      )
    ).toEqual({ kind: 'guest' });

    expect(
      resolvePreviewAuthor(
        {
          messageContext: messageContext({
            sender_id: `bot|${BOT_UUID}`,
            imported_author: { name: 'Slack Alex' },
          }),
        },
        resolveUser
      )
    ).toEqual({ kind: 'text', text: 'Slack Alex' });
  });

  it('routes bot and team item owners to their live resolvers', () => {
    expect(
      resolvePreviewAuthor({ owner: `bot|${BOT_UUID}` }, resolveUser)
    ).toEqual({
      kind: 'bot_owner',
      botId: BOT_UUID,
    });

    expect(resolvePreviewAuthor({ owner: TEAM_UUID }, resolveUser)).toEqual({
      kind: 'team_owner',
      teamId: TEAM_UUID,
    });
  });

  it('resolves human users and preserves plain email preview senders', () => {
    expect(
      resolvePreviewAuthor({ owner: 'macro|ada@example.com' }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: 'Ada Lovelace',
    });

    expect(
      resolvePreviewAuthor({ owner: 'macro|new@example.com' }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: 'new@example.com',
    });

    expect(
      resolvePreviewAuthor({ owner: 'sender@example.com' }, resolveUser)
    ).toEqual({
      kind: 'text',
      text: 'sender@example.com',
    });
  });

  it('reports whether a preview has an author to display', () => {
    expect(hasPreviewAuthor({})).toBe(false);
    expect(hasPreviewAuthor({ owner: '   ' })).toBe(false);
    expect(hasPreviewAuthor({ owner: `bot|${BOT_UUID}` })).toBe(true);
    expect(hasPreviewAuthor({ messageContext: messageContext() })).toBe(true);
  });
});

describe('resolveBotMessageName', () => {
  it('returns undefined for empty or whitespace bot names so callers fall back', () => {
    expect(
      resolveBotMessageName(`bot|${BOT_UUID}`, {
        type: 'bot',
        id: BOT_UUID,
        name: '',
      })
    ).toBeUndefined();

    expect(
      resolveBotMessageName(`bot|${BOT_UUID}`, {
        type: 'bot',
        id: BOT_UUID,
        name: '   ',
      })
    ).toBeUndefined();
  });

  it('trims non-empty bot names and triggered_via values', () => {
    expect(
      resolveBotMessageName(`bot|${BOT_UUID}`, {
        type: 'bot',
        id: BOT_UUID,
        name: '  Codex Bot  ',
      })
    ).toBe('Codex Bot');

    expect(
      resolveBotMessageName(`bot|${BOT_UUID}`, {
        type: 'bot',
        id: BOT_UUID,
        name: 'Codex Bot',
        triggered_via: '  Claude Code  ',
      })
    ).toBe('Claude Code');
  });
});

describe('resolveBotOwnerName', () => {
  it('returns undefined for blank bot owner names even when deleted', () => {
    expect(resolveBotOwnerName({ name: '', deleted: false })).toBeUndefined();
    expect(resolveBotOwnerName({ name: '   ', deleted: true })).toBeUndefined();
  });

  it('preserves trimmed live and deleted bot owner names', () => {
    expect(resolveBotOwnerName({ name: '  Deploy Bot ', deleted: false })).toBe(
      'Deploy Bot'
    );
    expect(resolveBotOwnerName({ name: 'Deploy Bot', deleted: true })).toBe(
      'Deploy Bot (deleted)'
    );
  });
});

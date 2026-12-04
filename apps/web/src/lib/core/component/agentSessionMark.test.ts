import { CODEX_BOT_ID } from '@core/constant/codexAgent';
import { CURSOR_BOT_ID } from '@core/constant/cursorAgent';
import { MACRO_AGENT_BOT_ID } from '@core/constant/macroAgent';
import { describe, expect, it } from 'vitest';
import { agentSessionMark } from './agentSessionMark';

const TEAM_BOT = '11111111-2222-3333-4444-555555555555';

describe('agentSessionMark', () => {
  it.each(['claude-code', 'claude_code', 'Claude-Code'])(
    'paints %s with the Claude mark in Claude orange',
    (harness) => {
      expect(agentSessionMark({ harness, botId: TEAM_BOT }).class).toBe(
        'text-brand-claude'
      );
    }
  );

  it('gives Codex and Cursor sessions their ink marks', () => {
    const codex = agentSessionMark({ harness: 'codex' });
    const cursor = agentSessionMark({ harness: 'cursor' });
    expect(codex.class).toBe('text-ink');
    expect(cursor.class).toBe('text-ink');
    expect(codex.Icon).not.toBe(cursor.Icon);
  });

  it('lets first-party Cursor and Codex bots win over a stale harness', () => {
    expect(
      agentSessionMark({ harness: 'opencode', botId: CURSOR_BOT_ID }).Icon
    ).toBe(agentSessionMark({ harness: 'cursor' }).Icon);
    expect(
      agentSessionMark({ harness: 'opencode', botId: CODEX_BOT_ID }).Icon
    ).toBe(agentSessionMark({ harness: 'codex' }).Icon);
  });

  it('uses the Macro mark for Macro runtimes and first-party Macro bots', () => {
    expect(agentSessionMark({ harness: 'macro-inmem' }).class).toBe(
      'text-accent'
    );
    expect(agentSessionMark({ botId: MACRO_AGENT_BOT_ID }).class).toBe(
      'text-accent'
    );
  });

  it.each([
    ['anthropic/claude-opus-4-6', 'text-brand-claude'],
    ['claude-sonnet-4-5', 'text-brand-claude'],
    ['openai/gpt-5.5', 'text-ink'],
    ['google/gemini-3-pro', 'text-ink'],
  ])('gives a Macro session on %s its provider mark', (model, tone) => {
    const mark = agentSessionMark({ harness: 'macro-inmem', model });
    expect(mark.class).toBe(tone);
    expect(mark.Icon).not.toBe(agentSessionMark({ harness: 'macro' }).Icon);
  });

  it('wears the Claude mark Claude Code sessions wear for a Claude model', () => {
    expect(
      agentSessionMark({ harness: 'macro', model: 'anthropic/claude-opus-4-6' })
        .Icon
    ).toBe(agentSessionMark({ harness: 'claude-code' }).Icon);
  });

  it('keeps the Macro mark when the model names no provider', () => {
    for (const model of [undefined, null, '', 'auto', 'unknown-model']) {
      expect(agentSessionMark({ harness: 'macro-inmem', model }).class).toBe(
        'text-accent'
      );
    }
  });

  it('gives a first-party Macro bot without a harness its model mark', () => {
    expect(
      agentSessionMark({ botId: MACRO_AGENT_BOT_ID, model: 'openai/gpt-5.5' })
        .class
    ).toBe('text-ink');
  });

  it('never lets the model override a partner runtime', () => {
    const model = 'openai/gpt-5.5';
    expect(agentSessionMark({ harness: 'claude-code', model }).class).toBe(
      'text-brand-claude'
    );
    expect(
      agentSessionMark({ harness: 'opencode', botId: CURSOR_BOT_ID, model })
        .Icon
    ).toBe(agentSessionMark({ harness: 'cursor' }).Icon);
    expect(
      agentSessionMark({ harness: 'opencode', botId: TEAM_BOT, model }).class
    ).toBe('text-chat');
  });

  it.each([undefined, 'hermes', 'opencode', 'unknown'])(
    'falls back to the neutral sparkle for %s',
    (harness) => {
      expect(agentSessionMark({ harness, botId: TEAM_BOT }).class).toBe(
        'text-chat'
      );
    }
  );
});

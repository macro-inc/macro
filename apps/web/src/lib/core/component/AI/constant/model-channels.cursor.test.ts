import { describe, expect, it } from 'vitest';
import { CURSOR_MODELS } from './cursor-models.fixture';
import {
  channelChoices,
  channelOf,
  channelRef,
  resolveSelection,
} from './model-channels';
import { modelLabel } from './model-label';

const MODELS = CURSOR_MODELS.models;

/** Every model in the Cursor listing, with the channel and release it follows, if any. */
const MEMBERSHIP: Record<string, [string, number[]] | undefined> = {
  default: undefined,
  'grok-4.6': undefined,
  'grok-4.5': undefined,
  'composer-2.5': undefined,
  'claude-opus-5': ['opus', [5]],
  'claude-opus-4-8': ['opus', [4, 8]],
  'claude-opus-4-7': ['opus', [4, 7]],
  'claude-opus-4-6': ['opus', [4, 6]],
  'claude-opus-4-5': ['opus', [4, 5]],
  'gpt-5.6-sol': ['sol', [5, 6]],
  'gpt-5.5': undefined,
  'gpt-5.6-terra': ['terra', [5, 6]],
  'gpt-5.4': undefined,
  'gpt-5.2': undefined,
  'gpt-5.6-luna': ['luna', [5, 6]],
  'gpt-5.4-mini': undefined,
  'gpt-5.4-nano': undefined,
  'gpt-5.1': undefined,
  'gpt-5-mini': undefined,
  'claude-fable-5-1': ['fable', [5, 1]],
  'claude-fable-5': ['fable', [5]],
  'gemini-3.8-flash': undefined,
  'gemini-3.7-flash': undefined,
  'gemini-3.6-flash': undefined,
  'gemini-3.1-pro': undefined,
  'gemini-3-flash': undefined,
  'gemini-3.5-flash': undefined,
  'gemini-2.5-flash': undefined,
  'claude-sonnet-5': ['sonnet', [5]],
  'claude-sonnet-4-6': ['sonnet', [4, 6]],
  'claude-sonnet-4-5': ['sonnet', [4, 5]],
  'claude-sonnet-4': ['sonnet', [4]],
  'gpt-5.3-codex': undefined,
  'claude-haiku-4-5': ['haiku', [4, 5]],
  'kimi-k3': undefined,
  'kimi-k2.7-code': undefined,
  'glm-5.2': undefined,
};

describe('Cursor model listing', () => {
  it('covers every model in the fixture', () => {
    expect(MODELS.map((model) => model.id).sort()).toEqual(
      Object.keys(MEMBERSHIP).sort()
    );
  });

  it.each(
    MODELS.map((model) => [model.name, model, MEMBERSHIP[model.id]] as const)
  )('%s', (_name, model, expected) => {
    const membership = channelOf(model);
    if (!expected) {
      expect(membership).toBeUndefined();
      return;
    }
    expect([membership?.channel.id, membership?.version]).toEqual(expected);
  });

  it.each([
    // Dotted ids, as `GET /v1/models` spells some releases.
    [{ id: 'claude-opus-4.8', name: 'Claude Opus 4.8' }, 'opus', [4, 8]],
    // A tier named only in the display name still joins its channel.
    [{ id: 'gpt-5.6', name: 'GPT-5.6 Sol' }, 'sol', [5, 6]],
  ] as const)('reads %o as %s %o', (model, channel, version) => {
    const membership = channelOf(model);
    expect([membership?.channel.id, membership?.version]).toEqual([
      channel,
      version,
    ]);
  });

  it('suggests the newest release of each channel Cursor offers, in registry order', () => {
    expect(
      channelChoices(MODELS).map(({ channel, latest }) => [
        channel.id,
        latest.id,
      ])
    ).toEqual([
      ['opus', 'claude-opus-5'],
      ['sonnet', 'claude-sonnet-5'],
      ['sol', 'gpt-5.6-sol'],
      ['fable', 'claude-fable-5-1'],
      ['haiku', 'claude-haiku-4-5'],
      ['terra', 'gpt-5.6-terra'],
      ['luna', 'gpt-5.6-luna'],
    ]);
  });

  it('resolves a channel to a Cursor id, and nothing for a channel Cursor lacks', () => {
    expect(resolveSelection(channelRef('opus'), MODELS)).toBe('claude-opus-5');
    expect(resolveSelection(channelRef('sol'), MODELS)).toBe('gpt-5.6-sol');
    expect(resolveSelection(channelRef('astra'), MODELS)).toBeUndefined();
    expect(resolveSelection('claude-opus-4-8', MODELS)).toBe('claude-opus-4-8');
  });

  it('names each channel row after its latest Cursor model', () => {
    expect(
      channelChoices(MODELS).map(({ latest }) =>
        modelLabel(latest.id, latest.name, latest.description)
      )
    ).toEqual([
      'Opus 5',
      'Sonnet 5',
      'GPT-5.6 Sol',
      'Fable 5.1',
      'Haiku 4.5',
      'GPT-5.6 Terra',
      'GPT-5.6 Luna',
    ]);
  });
});

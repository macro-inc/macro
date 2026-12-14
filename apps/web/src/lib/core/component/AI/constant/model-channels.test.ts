import { describe, expect, it } from 'vitest';
import {
  assertConcreteModel,
  channelChoices,
  channelOf,
  channelRef,
  latestInChannel,
  parseSelection,
  resolveSelection,
  selectionChannel,
  selectionForModel,
  upgradeLegacySelection,
} from './model-channels';

describe('channelOf', () => {
  it.each([
    // In-memory Macro agent ids (the label is the raw id).
    [{ id: 'openai/gpt-6-astra' }, 'astra', [6]],
    [{ id: 'openai/gpt-6.1-astra' }, 'astra', [6, 1]],
    [{ id: 'openai/gpt-6.2-sol' }, 'sol', [6, 2]],
    [{ id: 'openai/gpt-6-luna' }, 'luna', [6]],
    [{ id: 'openai/gpt-6.1-terra' }, 'terra', [6, 1]],
    [
      { id: 'openai/gpt-5.6-terra', name: 'OpenAI/GPT-5.6 Terra' },
      'terra',
      [5, 6],
    ],
    [{ id: 'anthropic/claude-opus-5-5' }, 'opus', [5, 5]],
    [{ id: 'anthropic/claude-sonnet-5-5' }, 'sonnet', [5, 5]],
    [{ id: 'anthropic/claude-haiku-5-5' }, 'haiku', [5, 5]],
    [{ id: 'google/gemini-4-hydrogen' }, 'hydrogen', [4]],
    [{ id: 'google/gemini-4-neon' }, 'neon', [4]],
    [{ id: 'google/gemini-4-carbon' }, 'carbon', [4]],
    [{ id: 'claude-3-7-sonnet-20250219' }, 'sonnet', [3, 7]],
    [{ id: 'claude-opus-4-1-2025-08-05' }, 'opus', [4, 1]],
    // Selector options, with a display label.
    [{ id: 'openai/gpt-6.1-astra', label: 'GPT-6.1 Astra' }, 'astra', [6, 1]],
    // Cursor display names on Cursor ids.
    [{ id: 'claude-opus-4-8', name: 'Claude Opus 4.8' }, 'opus', [4, 8]],
    [{ id: 'gpt-5.6-sol', name: 'GPT-5.6 Sol' }, 'sol', [5, 6]],
    [{ id: 'claude-4.5-sonnet', name: 'Claude 4.5 Sonnet' }, 'sonnet', [4, 5]],
    // Claude Code aliases: no version, and a 1M-context listing.
    [{ id: 'sonnet', name: 'Sonnet' }, 'sonnet', undefined],
    [{ id: 'opus[1m]', name: 'Opus (1M context)' }, 'opus', undefined],
    [{ id: 'claude-fable-5[1m]', name: 'Fable' }, 'fable', [5]],
  ] as const)('%o is in %s at %o', (option, channel, version) => {
    const membership = channelOf(option);
    expect(membership?.channel.id).toBe(channel);
    expect(membership?.version).toEqual(version);
  });

  it.each([
    // Variants never join a channel.
    { id: 'claude-4.5-sonnet-thinking', name: 'Claude 4.5 Sonnet Thinking' },
    { id: 'opus-fast', label: 'Opus 5.5 Fast' },
    { id: 'sol-high', label: 'GPT-5.6 Sol High' },
    { id: 'openai/gpt-6-astra-mini' },
    { id: 'openai/gpt-6-astra-codex' },
    { id: 'claude-opus-4-5', name: 'Opus 4.5 [beta]' },
    // A harness default names a channel model only in its description.
    {
      id: 'default',
      name: 'Default (recommended)',
      description: 'Use the default model (currently Opus 5 (1M context))',
    },
    // Models outside every channel.
    { id: 'auto', label: 'Auto' },
    { id: 'fireworks/kimi-k3' },
    { id: 'openai/gpt-5.5' },
  ])('%o is in no channel', (option) => {
    expect(channelOf(option)).toBeUndefined();
  });

  it('marks long-context listings', () => {
    expect(channelOf({ id: 'opus[1m]' })?.extendedContext).toBe(true);
    expect(channelOf({ id: 'opus' })?.extendedContext).toBe(false);
  });
});

describe('latestInChannel', () => {
  it.each([
    [
      'the highest version',
      'astra',
      [
        { id: 'openai/gpt-6.1-astra' },
        { id: 'openai/gpt-6-astra' },
        { id: 'openai/gpt-6-astra-mini' },
      ],
      'openai/gpt-6.1-astra',
    ],
    [
      'a numeric, not textual, version order',
      'sol',
      [{ id: 'openai/gpt-6.10-sol' }, { id: 'openai/gpt-6.9-sol' }],
      'openai/gpt-6.10-sol',
    ],
    [
      'a harness alias over any version',
      'opus',
      [{ id: 'claude-opus-9' }, { id: 'opus[1m]' }],
      'opus[1m]',
    ],
    [
      'the plain listing over a long-context one of the same release',
      'fable',
      [{ id: 'claude-fable-5[1m]' }, { id: 'claude-fable-5' }],
      'claude-fable-5',
    ],
    [
      'the first listed of equal releases',
      'sonnet',
      [
        { id: 'anthropic/claude-sonnet-5-5' },
        { id: 'claude-sonnet-5.5', name: 'Sonnet 5.5' },
      ],
      'anthropic/claude-sonnet-5-5',
    ],
    [
      'nothing for a channel with no member',
      'luna',
      [{ id: 'auto' }],
      undefined,
    ],
  ] as const)('picks %s', (_case, channel, catalog, expected) => {
    expect(latestInChannel<{ id: string }>(channel, catalog)?.id).toBe(
      expected
    );
  });
});

describe('channelChoices', () => {
  it('lists present channels in registry order with their latest model', () => {
    const choices = channelChoices([
      { id: 'openai/gpt-6-astra' },
      { id: 'fireworks/kimi-k3' },
      { id: 'anthropic/claude-sonnet-5-5' },
      { id: 'openai/gpt-6.1-astra' },
      { id: 'anthropic/claude-opus-5-5' },
    ]);
    expect(
      choices.map(({ channel, latest }) => [channel.id, latest.id])
    ).toEqual([
      ['opus', 'anthropic/claude-opus-5-5'],
      ['sonnet', 'anthropic/claude-sonnet-5-5'],
      ['astra', 'openai/gpt-6.1-astra'],
    ]);
  });
});

describe('selections', () => {
  const catalog = [
    { id: 'openai/gpt-6-astra' },
    { id: 'openai/gpt-6.1-astra' },
  ];

  it('resolves a channel to its latest model and keeps a pin', () => {
    expect(resolveSelection(channelRef('astra'), catalog)).toBe(
      'openai/gpt-6.1-astra'
    );
    expect(resolveSelection('openai/gpt-6-astra', catalog)).toBe(
      'openai/gpt-6-astra'
    );
    expect(resolveSelection(channelRef('sol'), catalog)).toBeUndefined();
    expect(resolveSelection('channel:retired', catalog)).toBeUndefined();
    expect(resolveSelection(undefined, catalog)).toBeUndefined();
  });

  it('parses what a selection names', () => {
    expect(parseSelection('channel:astra')).toMatchObject({
      kind: 'channel',
      channel: { id: 'astra' },
    });
    expect(parseSelection('openai/gpt-6-astra')).toEqual({
      kind: 'model',
      id: 'openai/gpt-6-astra',
    });
    expect(parseSelection('channel:retired')).toBeUndefined();
    expect(selectionChannel('channel:sol')).toBe('sol');
    expect(selectionChannel('openai/gpt-6.2-sol')).toBeUndefined();
  });

  it('reads an unpicked model as its channel only while it is the latest', () => {
    expect(selectionForModel('openai/gpt-6.1-astra', catalog)).toBe(
      'channel:astra'
    );
    expect(selectionForModel('openai/gpt-6-astra', catalog)).toBe(
      'openai/gpt-6-astra'
    );
    expect(selectionForModel('fireworks/kimi-k3', catalog)).toBe(
      'fireworks/kimi-k3'
    );
  });

  it('upgrades a legacy id of any release to its channel', () => {
    expect(upgradeLegacySelection('openai/gpt-6-astra')).toBe('channel:astra');
    expect(upgradeLegacySelection('openai/gpt-6.1-sol')).toBe('channel:sol');
    expect(upgradeLegacySelection('fireworks/kimi-k3')).toBe(
      'fireworks/kimi-k3'
    );
    expect(upgradeLegacySelection('auto')).toBe('auto');
  });

  it('refuses to send a channel ref', () => {
    expect(assertConcreteModel('openai/gpt-6-astra')).toBe(
      'openai/gpt-6-astra'
    );
    expect(assertConcreteModel(undefined)).toBeUndefined();
    expect(() => assertConcreteModel('channel:astra')).toThrow();
  });
});

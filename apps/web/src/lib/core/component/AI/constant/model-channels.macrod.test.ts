import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import {
  channelChoices,
  channelOf,
  channelRef,
  latestInChannel,
  resolveSelection,
} from './model-channels';
import { modelLabel } from './model-label';

type ModelOption = { id: string; name: string; description?: string };

const repositoryRoot = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../../../../../../..'
);

type ConfigOption = {
  id?: unknown;
  options?: { value: string; name: string; description?: string }[];
};

/** The first `model` config option anywhere in one transcript record. */
function modelOption(value: unknown): ConfigOption | undefined {
  if (Array.isArray(value)) {
    for (const item of value) {
      const found = modelOption(item);
      if (found) return found;
    }
    return undefined;
  }
  if (!value || typeof value !== 'object') return undefined;
  const record = value as Record<string, unknown>;
  if (record.id === 'model' && Array.isArray(record.options))
    return record as ConfigOption;
  for (const child of Object.values(record)) {
    const found = modelOption(child);
    if (found) return found;
  }
  return undefined;
}

/**
 * The model choices a real Claude Code reported over ACP `session/new`, as
 * macrod's probe stores them: one option per `value`.
 */
function claudeCodeModels(): ModelOption[] {
  const transcript = readFileSync(
    resolve(
      repositoryRoot,
      'crates/ai/folds/agent_fold/core/fixtures/real/subagent_claude_code.jsonl'
    ),
    'utf8'
  );
  for (const line of transcript.split('\n')) {
    if (!line.includes('"id":"model"')) continue;
    const model = modelOption(JSON.parse(line));
    if (model?.options)
      return model.options.map((option) => ({
        id: option.value,
        name: option.name,
        description: option.description,
      }));
  }
  throw new Error('fixture has no model config option');
}

/** How the selector labels a harness's option. */
const label = (option: ModelOption | undefined) =>
  option && modelLabel(option.id, option.name, option.description);

describe('Claude Code on a paired machine', () => {
  const models = claudeCodeModels();

  it('reads the real fixture', () => {
    expect(models.map((model) => model.id)).toEqual([
      'default',
      'opus[1m]',
      'claude-fable-5[1m]',
      'sonnet',
      'haiku',
    ]);
  });

  it('follows Opus to its alias, named for the release its description gives', () => {
    expect(resolveSelection(channelRef('opus'), models)).toBe('opus[1m]');
    expect(label(latestInChannel('opus', models))).toBe('Opus 5 (1M context)');
  });

  it('offers one row per channel, aliases as they are, and never default', () => {
    // In registry order, which is the selector's; compared as a set here.
    expect(
      channelChoices(models)
        .map(({ channel, latest }) => [channel.id, latest.id, label(latest)])
        .sort(([a], [b]) => String(a).localeCompare(String(b)))
    ).toEqual([
      ['fable', 'claude-fable-5[1m]', 'Fable 5'],
      ['haiku', 'haiku', 'Haiku 4.5'],
      ['opus', 'opus[1m]', 'Opus 5 (1M context)'],
      ['sonnet', 'sonnet', 'Sonnet 5'],
    ]);
    expect(channelOf(models[0] ?? { id: 'default' })).toBeUndefined();
  });

  it('keeps an alias versionless even though its name now says the release', () => {
    expect(
      channelOf({ id: 'sonnet', name: 'Sonnet', description: 'Sonnet 5' })
    ).toMatchObject({ version: undefined, channel: { id: 'sonnet' } });
  });

  it('prefers the alias to a versioned member, which the alias already tracks', () => {
    const catalog = [
      { id: 'claude-opus-5-5', name: 'Opus 5.5' },
      ...models,
      { id: 'claude-opus-6', name: 'Opus 6' },
    ];
    expect(resolveSelection(channelRef('opus'), catalog)).toBe('opus[1m]');
  });

  it('falls back to the plain name when the description names no release', () => {
    const catalog = [{ id: 'opus', name: 'Opus', description: 'Best model' }];
    expect(resolveSelection(channelRef('opus'), catalog)).toBe('opus');
    expect(label(latestInChannel('opus', catalog))).toBe('Opus');
  });
});

describe('Codex on a paired machine', () => {
  // Codex lists concrete slugs (its `~/.codex/models_cache.json` names).
  const models: ModelOption[] = [
    { id: 'gpt-6-luna', name: 'GPT-6-Luna' },
    { id: 'gpt-5.6-terra', name: 'GPT-5.6-Terra' },
    { id: 'gpt-5.6-luna', name: 'GPT-5.6-Luna' },
    { id: 'gpt-6-astra', name: 'GPT-6 Astra' },
    { id: 'gpt-6.1-astra', name: 'GPT-6.1 Astra' },
    { id: 'gpt-6.1-astra-fast', name: 'GPT-6.1 Astra Fast' },
    { id: 'gpt-5.6', name: 'gpt-5.6' },
  ];

  it('follows Astra to its newest release by version', () => {
    expect(resolveSelection(channelRef('astra'), models)).toBe('gpt-6.1-astra');
    expect(resolveSelection(channelRef('luna'), models)).toBe('gpt-6-luna');
  });

  it('leaves tierless and other-tier slugs out of every channel', () => {
    expect(channelOf({ id: 'gpt-5.6', name: 'gpt-5.6' })).toBeUndefined();
    expect(channelOf({ id: 'gpt-5.6-terra', name: 'GPT-5.6-Terra' })).toBe(
      undefined
    );
    expect(
      channelChoices(models).map(({ channel, latest }) => [
        channel.id,
        latest.id,
      ])
    ).toEqual([
      ['astra', 'gpt-6.1-astra'],
      ['luna', 'gpt-6-luna'],
    ]);
  });

  it('resolves a channel with no member here to nothing', () => {
    expect(resolveSelection(channelRef('sol'), models)).toBeUndefined();
  });
});

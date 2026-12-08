import { describe, expect, it } from 'vitest';
import { catalogModelLabel, modelLabel } from './model-label';

describe('modelLabel', () => {
  it('prefers the house name for models the app routes itself', () => {
    expect(modelLabel('anthropic/claude-sonnet-5-5')).toBe('Sonnet 5.5');
    expect(modelLabel('openai/gpt-5.6-mini')).toBe('GPT-5.6 mini');
    // Runtimes that drop the provider segment still get the house name.
    expect(modelLabel('claude-opus-5-5')).toBe('Opus 5.5');
    expect(modelLabel('claude-haiku-4-5')).toBe('Haiku 4.5');
    expect(modelLabel('fireworks/kimi-k3')).toBe('Kimi K3');
    expect(modelLabel('kimi-k3')).toBe('Kimi K3');
    expect(modelLabel('fireworks/deepseek-v4p1-flash-1017')).toBe(
      'DeepSeek V4.1 Flash'
    );
    expect(modelLabel('fireworks/muse-glimmer-30b')).toBe('Muse Glimmer');
    expect(modelLabel('fireworks/glm-5p3')).toBe('GLM 5.3');
    expect(modelLabel('fireworks/glm-5p3-flash')).toBe('GLM 5.3 Flash');
    expect(modelLabel('fireworks/qwen3p8-max')).toBe('Qwen 3.8 Max');
    expect(modelLabel('fireworks/minimax-m3')).toBe('MiniMax M3');
    expect(modelLabel('cerebras/gpt-oss-120b')).toBe('GPT OSS 120B');
    expect(modelLabel('fireworks/nemotron-lightning-3p5-30b-a3b')).toBe(
      'Nemotron Lightning 3.5 30B A3B'
    );
    expect(modelLabel('google/gemini-4-hydrogen')).toBe('Gemini 4 Hydrogen');
    expect(modelLabel('gemini-4-hydrogen')).toBe('Gemini 4 Hydrogen');
  });

  it('reads an unknown slug as a name rather than showing it raw', () => {
    expect(modelLabel('anthropic/claude-sonnet-3.8')).toBe('Sonnet 3.8');
    // Retired Claude ids a session row may still carry read as names too.
    expect(modelLabel('anthropic/claude-sonnet-5')).toBe('Sonnet 5');
    expect(modelLabel('openai/gpt-5.5')).toBe('GPT-5.5');
    expect(modelLabel('openai/gpt-5-mini')).toBe('GPT-5 mini');
    expect(modelLabel('google/gemini-3.8-flash')).toBe('Gemini 3.8 Flash');
    expect(modelLabel('claude-3-7-sonnet-20250219')).toBe('3.7 Sonnet');
  });

  it('keeps a display name the runtime actually has', () => {
    expect(modelLabel('opus-5-high', 'Claude Opus 5 High')).toBe('Opus 5 High');
    expect(modelLabel('default', 'Auto')).toBe('Auto');
  });

  it('ignores a name that is only the id again', () => {
    // How a harness with no catalog names says it has no name for the model.
    expect(modelLabel('claude-sonnet-3.8', 'claude-sonnet-3.8')).toBe(
      'Sonnet 3.8'
    );
  });

  it('falls back to a placeholder before a model is known', () => {
    expect(modelLabel(undefined)).toBe('Model');
  });

  it("names the model a runtime's default choice resolves to", () => {
    // Claude Code ACP names the resolved model in the description.
    expect(modelLabel('default', 'Default (recommended)', 'Opus 4.8')).toBe(
      'Opus 4.8 (default)'
    );
    expect(modelLabel('default', 'Default', 'claude-opus-4-8')).toBe(
      'Opus 4.8 (default)'
    );
    expect(
      modelLabel(
        'default',
        'Default (recommended)',
        'Use the default model (currently Sonnet 4.5) · $3/$15 per Mtok'
      )
    ).toBe('Sonnet 4.5 (default)');
    // Without a resolved model there is nothing better to say.
    expect(modelLabel('default', 'Default')).toBe('Default');
    expect(modelLabel('default')).toBe('Default');
    // A default the runtime named itself keeps its name (Cursor's Auto).
    expect(modelLabel('default', 'Auto', 'Picks a model for you')).toBe('Auto');
  });

  it('names a versionless alias for the release its description gives', () => {
    // Claude Code's aliases, as it lists them over ACP.
    expect(
      modelLabel(
        'opus[1m]',
        'Opus (1M context)',
        'Opus 5 with 1M context · Best for everyday, complex tasks'
      )
    ).toBe('Opus 5 (1M context)');
    expect(modelLabel('haiku', 'Haiku', 'Haiku 4.5 · Fastest')).toBe(
      'Haiku 4.5'
    );
    expect(
      modelLabel('claude-fable-5[1m]', 'Fable', 'Fable 5 · Most capable')
    ).toBe('Fable 5');
    expect(modelLabel('sonnet', undefined, 'Sonnet 5 · Efficient')).toBe(
      'Sonnet 5'
    );
    // A description that names something else, or no release, changes nothing.
    expect(modelLabel('opus', 'Opus', 'Best for everyday tasks')).toBe('Opus');
    expect(modelLabel('sonnet', 'Sonnet', 'Haiku 4.5 · Fastest')).toBe(
      'Sonnet'
    );
    expect(modelLabel('claude', 'Claude', 'Claude 4.5 Sonnet · …')).toBe(
      'Claude'
    );
    // A name that already has a version keeps it.
    expect(
      modelLabel('claude-opus-4-8', 'Claude Opus 4.8', 'Opus 4.9 · newer')
    ).toBe('Opus 4.8');
  });

  it("names a default's release without the listing's details", () => {
    expect(
      modelLabel(
        'default',
        'Default (recommended)',
        'Opus 5 with 1M context · Best for everyday, complex tasks'
      )
    ).toBe('Opus 5 (default)');
    expect(
      modelLabel(
        'default',
        'Default (recommended)',
        'Use the default model (currently Opus 5 (1M context)) · $5/$25 per Mtok'
      )
    ).toBe('Opus 5 (1M context) (default)');
    expect(modelLabel('default', 'Default', 'claude opus 4.8')).toBe(
      'Opus 4.8 (default)'
    );
    expect(modelLabel('default', 'Default', 'Opus with 1M context')).toBe(
      'Opus (default)'
    );
  });

  it("reads a catalog option's name and description", () => {
    const options = [
      { id: 'default', name: 'Default (recommended)', description: 'Opus 4.8' },
      { id: 'sonnet', name: 'Sonnet', description: 'Sonnet 4.6' },
    ];
    expect(catalogModelLabel('default', options)).toBe('Opus 4.8 (default)');
    expect(catalogModelLabel('sonnet', options)).toBe('Sonnet 4.6');
    expect(catalogModelLabel('default', [])).toBe('Default');
  });
});

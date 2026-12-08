import type { LoadAgentModelsResponse } from '@service-agent-harness/generated/schemas';

/**
 * Cursor's model list as model discovery returns it for the Cursor harness.
 *
 * The ids and names are Cursor's own, captured from a real Cursor session
 * (`crates/folds/agent_fold/fixtures/real/subagent_cursor.jsonl`). The order
 * and `group` are what `cursor_model_config_options`
 * (`crates/cursor_cloud_agents/src/domain/model_options.rs`) makes of that
 * listing: families by first appearance (`CursorModel::family`, the words
 * before the version), flattened group by group, with Cursor's `default`
 * (Auto) on its own.
 */
export const CURSOR_MODELS = {
  status: 'available',
  currentModel: 'default',
  cachedAt: null,
  models: [
    { id: 'default', name: 'Auto', description: null, group: 'Auto' },
    {
      id: 'grok-4.6',
      name: 'Cursor Grok 4.6',
      description: null,
      group: 'Cursor Grok',
    },
    {
      id: 'grok-4.5',
      name: 'Cursor Grok 4.5',
      description: null,
      group: 'Cursor Grok',
    },
    {
      id: 'composer-2.5',
      name: 'Composer 2.5',
      description: null,
      group: 'Composer',
    },
    {
      id: 'claude-opus-5',
      name: 'Claude Opus 5',
      description: null,
      group: 'Claude Opus',
    },
    {
      id: 'claude-opus-4-8',
      name: 'Claude Opus 4.8',
      description: null,
      group: 'Claude Opus',
    },
    {
      id: 'claude-opus-4-7',
      name: 'Claude Opus 4.7',
      description: null,
      group: 'Claude Opus',
    },
    {
      id: 'claude-opus-4-6',
      name: 'Claude Opus 4.6',
      description: null,
      group: 'Claude Opus',
    },
    {
      id: 'claude-opus-4-5',
      name: 'Claude Opus 4.5',
      description: null,
      group: 'Claude Opus',
    },
    { id: 'gpt-5.6-sol', name: 'GPT-5.6 Sol', description: null, group: 'GPT' },
    { id: 'gpt-5.5', name: 'GPT-5.5', description: null, group: 'GPT' },
    {
      id: 'gpt-5.6-terra',
      name: 'GPT-5.6 Terra',
      description: null,
      group: 'GPT',
    },
    { id: 'gpt-5.4', name: 'GPT-5.4', description: null, group: 'GPT' },
    { id: 'gpt-5.2', name: 'GPT-5.2', description: null, group: 'GPT' },
    {
      id: 'gpt-5.6-luna',
      name: 'GPT-5.6 Luna',
      description: null,
      group: 'GPT',
    },
    {
      id: 'gpt-5.4-mini',
      name: 'GPT-5.4 Mini',
      description: null,
      group: 'GPT',
    },
    {
      id: 'gpt-5.4-nano',
      name: 'GPT-5.4 Nano',
      description: null,
      group: 'GPT',
    },
    { id: 'gpt-5.1', name: 'GPT-5.1', description: null, group: 'GPT' },
    { id: 'gpt-5-mini', name: 'GPT-5 Mini', description: null, group: 'GPT' },
    {
      id: 'claude-fable-5-1',
      name: 'Claude Fable 5.1',
      description: null,
      group: 'Claude Fable',
    },
    {
      id: 'claude-fable-5',
      name: 'Claude Fable 5',
      description: null,
      group: 'Claude Fable',
    },
    {
      id: 'gemini-3.8-flash',
      name: 'Gemini 3.8 Flash',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'gemini-3.7-flash',
      name: 'Gemini 3.7 Flash',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'gemini-3.6-flash',
      name: 'Gemini 3.6 Flash',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'gemini-3.1-pro',
      name: 'Gemini 3.1 Pro',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'gemini-3-flash',
      name: 'Gemini 3 Flash',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'gemini-3.5-flash',
      name: 'Gemini 3.5 Flash',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'gemini-2.5-flash',
      name: 'Gemini 2.5 Flash',
      description: null,
      group: 'Gemini',
    },
    {
      id: 'claude-sonnet-5',
      name: 'Claude Sonnet 5',
      description: null,
      group: 'Claude Sonnet',
    },
    {
      id: 'claude-sonnet-4-6',
      name: 'Claude Sonnet 4.6',
      description: null,
      group: 'Claude Sonnet',
    },
    {
      id: 'claude-sonnet-4-5',
      name: 'Claude Sonnet 4.5',
      description: null,
      group: 'Claude Sonnet',
    },
    {
      id: 'claude-sonnet-4',
      name: 'Claude Sonnet 4',
      description: null,
      group: 'Claude Sonnet',
    },
    {
      id: 'gpt-5.3-codex',
      name: 'Codex 5.3',
      description: null,
      group: 'Codex',
    },
    {
      id: 'claude-haiku-4-5',
      name: 'Claude Haiku 4.5',
      description: null,
      group: 'Claude Haiku',
    },
    { id: 'kimi-k3', name: 'Kimi K3', description: null, group: 'Kimi' },
    {
      id: 'kimi-k2.7-code',
      name: 'Kimi K2.7 Code',
      description: null,
      group: 'Kimi',
    },
    { id: 'glm-5.2', name: 'GLM 5.2', description: null, group: 'GLM' },
  ],
} satisfies LoadAgentModelsResponse;

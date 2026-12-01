/** The models the eval runs, by short name, and their provider keys from Doppler. */
import type { Completion, CompletionRequest, Provider } from '../types';
import * as anthropic from './anthropic';
import * as google from './google';
import * as openai from './openai';

export interface ModelSpec {
  /** Short name used in result paths. */
  name: string;
  provider: Provider;
  /** The provider's model id (`crates/chat/src/domain/models/model_access.rs`). */
  id: string;
}

export const MODELS: ModelSpec[] = [
  { name: 'sonnet-5.5', provider: 'anthropic', id: 'claude-sonnet-5-5' },
  { name: 'opus-5.5', provider: 'anthropic', id: 'claude-opus-5-5' },
  { name: 'gpt-6-astra', provider: 'openai', id: 'gpt-6-astra' },
  { name: 'gemini-4-hydrogen', provider: 'google', id: 'gemini-4-hydrogen' },
];

const KEY_NAMES: Record<Provider, string> = {
  anthropic: 'ANTHROPIC_API_KEY',
  openai: 'OPENAI_API_KEY',
  google: 'GOOGLE_GENERATIVE_AI_API_KEY',
};

const keys = new Map<Provider, string>();

/** The environment's key, else Doppler's local config, else agent-harness-service dev. Never printed. */
export function providerKey(provider: Provider): string {
  const cached = keys.get(provider);
  if (cached) return cached;
  const name = KEY_NAMES[provider];
  let key = process.env[name] ?? '';
  for (const [project, config] of [
    ['local', 'lcl_personal'],
    ['agent-harness-service', 'dev'],
  ]) {
    if (key) break;
    const result = Bun.spawnSync(['doppler', 'secrets', 'get', name, '--plain', '-p', project, '-c', config]);
    if (result.exitCode === 0) key = result.stdout.toString().trim();
  }
  if (!key) throw new Error(`No ${name}: set it or sign in to Doppler.`);
  keys.set(provider, key);
  return key;
}

export function complete(model: ModelSpec, request: Omit<CompletionRequest, 'model'>): Promise<Completion> {
  const full = { ...request, model: model.id };
  const key = providerKey(model.provider);
  switch (model.provider) {
    case 'anthropic':
      return anthropic.complete(key, full);
    case 'openai':
      return openai.complete(key, full);
    case 'google':
      return google.complete(key, full);
  }
}

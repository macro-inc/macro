/**
 * Which model a teammate's wakes run on, as data: a provider-qualified id
 * like `anthropic/claude-sonnet-5-5`, and where each provider is reached
 * from the teammate's process. Every provider goes through the relay to a
 * Macro gateway, whose allowlist decides which models are valid; nothing
 * here keeps a list of its own.
 */
import { match } from 'ts-pattern';

/** The providers a teammate's model can come from, each behind a Macro gateway. */
export const providers = ['anthropic', 'openai', 'google'] as const;

export type Provider = (typeof providers)[number];

export type ModelChoice = {
  readonly provider: Provider;
  /** The provider's own model id, e.g. `claude-sonnet-5-5`. */
  readonly id: string;
};

const isProvider = (name: string): name is Provider =>
  providers.some((provider) => provider === name);

/** A configured model (`<provider>/<id>`), or why it can't be one. */
export const modelChoice = (
  configured: string
):
  | { readonly kind: 'model'; readonly model: ModelChoice }
  | { readonly kind: 'invalid'; readonly reason: string } => {
  const [provider, ...rest] = configured.split('/');
  const id = rest.join('/');
  if (provider === undefined || id === '')
    return {
      kind: 'invalid',
      reason: `model "${configured}" is not "<provider>/<model>"`,
    };
  if (!isProvider(provider))
    return {
      kind: 'invalid',
      reason: `model "${configured}": the provider is one of ${providers.join(', ')}`,
    };
  return { kind: 'model', model: { provider, id } };
};

/**
 * The relay's path to a provider's gateway, which Pi's provider client is
 * pointed at: each client appends its own API's path (`/v1/messages`,
 * `/responses`, `/models/{model}:streamGenerateContent`).
 */
export const relayPath = (provider: Provider): string =>
  match(provider)
    .with('anthropic', () => 'anthropic')
    .with('openai', () => 'brain/openai/v1')
    .with('google', () => 'brain/google/v1beta')
    .exhaustive();

/** How hard a wake's model reasons before it answers, in Pi's levels; a model without reasoning ignores it. */
export const thinkingLevels = [
  'off',
  'minimal',
  'low',
  'medium',
  'high',
  'xhigh',
  'max',
] as const;

export type Thinking = (typeof thinkingLevels)[number];

/** The model id the session and spans record, e.g. `anthropic/claude-sonnet-5-5`. */
export const modelName = ({ provider, id }: ModelChoice): string =>
  `${provider}/${id}`;

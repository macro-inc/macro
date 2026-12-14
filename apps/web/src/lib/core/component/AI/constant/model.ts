import OpenAiIcon from '@core/component/AI/assets/openai.svg';
import ClaudeIcon from '@icon/wide-claude.svg';
import GoogleIcon from '@phosphor-fill/google-logo-fill.svg';
import { FreeTierModel } from '@service-cognition/generated/schemas/freeTierModel';

/**
 * Frontend-owned set of model ids. These are the `provider/model` ids the
 * backend router expects as plain strings (the provider segment is how routing
 * picks the provider) — the backend `AgentModel` enum is intentionally not
 * exposed to the frontend. Reference these constants instead of hardcoding
 * strings.
 *
 * Sonnet 5.5, Opus 5.5 and Haiku 5.5 are the current Anthropic generation,
 * GPT-6.3 Astra, GPT-6.2 Sol, GPT-6.1 Terra and GPT-6 Luna the current OpenAI
 * one, and Gemini 4
 * Hydrogen the current Google one. A persisted
 * chat on a retired model opens on its replacement ({@link RETIRED_MODELS});
 * other ids that are absent here fall back to the default.
 */
export const Model = {
  sonnet55: 'anthropic/claude-sonnet-5-5',
  opus55: 'anthropic/claude-opus-5-5',
  haiku55: 'anthropic/claude-haiku-5-5',
  gpt63Astra: 'openai/gpt-6.3-astra',
  gpt62Sol: 'openai/gpt-6.2-sol',
  gpt61Terra: 'openai/gpt-6.1-terra',
  gpt6Luna: 'openai/gpt-6-luna',
  gemini4Hydrogen: 'google/gemini-4-hydrogen',
} as const;

// `Model` is both a value (the const above) and a type (the union of api ids).
export type Model = (typeof Model)[keyof typeof Model];
/** Alias kept for existing call sites. */
export type TModel = Model;

/**
 * Retired model ids and the model each one became. Mirrors the backend's
 * `agent_loop::current_model` (release channels), which upgrades the same ids when a
 * stale client sends one; this copy lets saved chats and drafts open on the
 * replacement instead of the default.
 */
export const RETIRED_MODELS: Readonly<Record<string, TModel>> = {
  'anthropic/claude-haiku-4-5': Model.haiku55,
  'openai/gpt-6-astra': Model.gpt63Astra,
  'openai/gpt-6.2-astra': Model.gpt63Astra,
  'openai/gpt-6.1-sol': Model.gpt62Sol,
  'openai/gpt-5.6': Model.gpt62Sol,
  'openai/gpt-5.5': Model.gpt62Sol,
  'openai/gpt-5.6-mini': Model.gpt6Luna,
  'openai/gpt-5-mini': Model.gpt6Luna,
  'google/gemini-3.8-flash': Model.gemini4Hydrogen,
};

type ExhaustiveMap = {
  [K in TModel]: any;
};

export const MODEL_PRETTYNAME: ExhaustiveMap = {
  'anthropic/claude-sonnet-5-5': 'Sonnet 5.5',
  'anthropic/claude-opus-5-5': 'Opus 5.5',
  'anthropic/claude-haiku-5-5': 'Haiku 5.5',
  'openai/gpt-6.3-astra': 'GPT-6.3 Astra',
  'openai/gpt-6.2-sol': 'GPT-6.2 Sol',
  'openai/gpt-6.1-terra': 'GPT-6.1 Terra',
  'openai/gpt-6-luna': 'GPT-6 Luna',
  'google/gemini-4-hydrogen': 'Gemini 4 Hydrogen',
} as const;

export const MODEL_PROVIDER_ICON: ExhaustiveMap = {
  'anthropic/claude-sonnet-5-5': ClaudeIcon,
  'anthropic/claude-opus-5-5': ClaudeIcon,
  'anthropic/claude-haiku-5-5': ClaudeIcon,
  'openai/gpt-6.3-astra': OpenAiIcon,
  'openai/gpt-6.2-sol': OpenAiIcon,
  'openai/gpt-6.1-terra': OpenAiIcon,
  'openai/gpt-6-luna': OpenAiIcon,
  'google/gemini-4-hydrogen': GoogleIcon,
};

/** Default model for paid users. */
export const DEFAULT_MODEL: TModel = Model.sonnet55;

/**
 * Models a free user may select, generated from the backend's free tier
 * (`chat::domain::models::FREE_MODEL`). Every other model is paid-only: the
 * backend rejects it with a 403, and the selector shows it locked, where
 * selecting one opens the paywall.
 */
export const FREE_MODELS: readonly TModel[] = Object.values(FreeTierModel);

/**
 * Default model for free users, and the model for AI that runs for every plan
 * without a model choice (e.g. Home suggestions).
 */
export const FREE_DEFAULT_MODEL: TModel = FREE_MODELS[0];

/** Models a paid user may select. */
export const PAID_MODELS: readonly TModel[] = Object.values(Model);

/**
 * Model for database AI: question answering, the database assistant, and chats
 * opened from a database. Available on both free and paid plans.
 */
export const DATABASE_MODEL: TModel = FREE_DEFAULT_MODEL;

/** The default model for a user given their paid entitlement. */
export function defaultModelForPlan(hasPaidAccess: boolean): TModel {
  return hasPaidAccess ? DEFAULT_MODEL : FREE_DEFAULT_MODEL;
}

/** The selectable models for a user given their paid entitlement. */
export function modelsForPlan(hasPaidAccess: boolean): readonly TModel[] {
  return hasPaidAccess ? PAID_MODELS : FREE_MODELS;
}

/** {@link DATABASE_MODEL} when the plan includes it, else the plan's default. */
export function databaseModelForPlan(hasPaidAccess: boolean): TModel {
  return modelsForPlan(hasPaidAccess).includes(DATABASE_MODEL)
    ? DATABASE_MODEL
    : defaultModelForPlan(hasPaidAccess);
}

/** Provider serving each model — mirrors the backend `provider` field. */
export const MODEL_PROVIDER: ExhaustiveMap = {
  'anthropic/claude-sonnet-5-5': 'anthropic',
  'anthropic/claude-opus-5-5': 'anthropic',
  'anthropic/claude-haiku-5-5': 'anthropic',
  'openai/gpt-6.3-astra': 'openai',
  'openai/gpt-6.2-sol': 'openai',
  'openai/gpt-6.1-terra': 'openai',
  'openai/gpt-6-luna': 'openai',
  'google/gemini-4-hydrogen': 'google',
} as const;

/** Options for {@link alternateProviderModel}. */
export type AlternateProviderModelOptions = {
  /**
   * The user's available models (in display order). The suggestion is drawn
   * only from these so we never propose a model the user can't use. When
   * omitted/empty, the full static model list is used.
   */
  candidates?: readonly TModel[];
  /**
   * Providers known to be failing this session. The suggestion avoids all of
   * them — so once Anthropic *and* OpenAI have failed we stop bouncing the user
   * between them and return `undefined` instead.
   */
  failedProviders?: Iterable<string>;
};

/**
 * Pick a model from a provider other than `current`'s — and other than any
 * provider already known to be failing this session — for recovering from a
 * provider outage. Returns `undefined` when no accessible model on a healthy
 * provider remains.
 */
export function alternateProviderModel(
  current: TModel,
  options?: AlternateProviderModelOptions
): TModel | undefined {
  // Exclude the current provider (always switch *away* from it) plus every
  // provider that has already failed this session.
  const excluded = new Set<string>(options?.failedProviders ?? []);
  excluded.add(MODEL_PROVIDER[current]);

  const candidates = options?.candidates;
  const pool = candidates && candidates.length > 0 ? candidates : PAID_MODELS;
  return pool.find((id) => !excluded.has(MODEL_PROVIDER[id]));
}

/** The model a saved id now means: a retired id's replacement, else the id. */
export function currentModelId(id: string): string {
  return Object.hasOwn(RETIRED_MODELS, id) ? RETIRED_MODELS[id] : id;
}

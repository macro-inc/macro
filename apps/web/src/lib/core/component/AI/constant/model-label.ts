/**
 * Readable model names, shared by every surface that shows one: the chat and
 * agent composers, the session side panel, and the transcript.
 *
 * Model ids reach the UI from three places — the frontend's own routed ids,
 * a harness's ACP catalog, and a session row — and only the first is
 * guaranteed to be in {@link MODEL_PRETTYNAME}. Harnesses that keep no
 * display name for a model (the in-memory Macro Agent among them) echo the
 * slug back as the name, so anything that renders the reported name verbatim
 * shows `claude-sonnet-5-5` where the rest of the app says "Sonnet 5.5". Route
 * those through {@link modelLabel} instead.
 */

import { MODEL_PRETTYNAME, type Model } from './model';

/**
 * House names for in-memory Macro models that are not in the closed chat
 * {@link Model} set. Keyed by the bare slug so a routed id and the bare id a
 * session row may store both resolve to one entry.
 */
const HARNESS_PRETTYNAME: Record<string, string> = {
  auto: 'Auto',
  'kimi-k3': 'Kimi K3',
  'deepseek-v4p1-flash-1017': 'DeepSeek V4.1 Flash',
  'muse-glimmer-30b': 'Muse Glimmer',
  'glm-5p3': 'GLM 5.3',
  'glm-5p3-flash': 'GLM 5.3 Flash',
  'qwen3p8-max': 'Qwen 3.8 Max',
  'minimax-m3': 'MiniMax M3',
  'gpt-oss-120b': 'GPT OSS 120B',
  'nemotron-lightning-3p5-30b-a3b': 'Nemotron Lightning 3.5 30B A3B',
  'gemini-4-hydrogen': 'Gemini 4 Hydrogen',
};

/** Vendor acronyms that read as shouting only when they are not shouted. */
const ACRONYMS = new Set(['gpt', 'ai', 'llm']);

/** Trailing qualifiers the house names keep lowercase ("GPT-5.6 mini"). */
const QUALIFIERS = new Set(['mini', 'nano', 'lite']);

const isVersion = (token: string) => /^\d+(\.\d+)*$/.test(token);

function formatToken(token: string): string {
  const lower = token.toLowerCase();
  if (ACRONYMS.has(lower)) return lower.toUpperCase();
  if (QUALIFIERS.has(lower)) return lower;
  if (isVersion(token)) return token;
  return token.charAt(0).toUpperCase() + token.slice(1);
}

/**
 * The words of a model id: the vendor prefix goes and the rest splits on
 * `-`, `_` and spaces, so `anthropic/claude-haiku-4-5` reads as `claude`,
 * `haiku`, `4`, `5`. A pinned release date ("claude-3-7-sonnet-20250219",
 * "gpt-6-astra-2026-05-01") is plumbing and is dropped.
 */
export function modelIdTokens(id: string): string[] {
  const tokens = id
    .trim()
    .replace(/^[\w.-]+\//, '')
    .replace(/[-_]\d{4}-\d{2}-\d{2}$/, '')
    .split(/[-_\s]+/)
    .filter(Boolean);
  if (tokens.length > 1 && /^\d{6,}$/.test(tokens.at(-1) ?? '')) tokens.pop();
  return tokens;
}

/**
 * A slug nobody has a name for, read as a name: `anthropic/claude-sonnet-3.8`
 * becomes "Sonnet 3.8" and `openai/gpt-5-mini` becomes "GPT-5 mini". The
 * vendor prefix goes because the provider logo beside the label already says
 * it, and split version parts (`haiku-4-5`) rejoin as one number.
 */
function humanizeModelId(id: string): string {
  const tokens = modelIdTokens(id);
  if (tokens.length > 1 && tokens[0]?.toLowerCase() === 'claude')
    tokens.shift();
  if (tokens.length === 0) return id;

  return tokens.reduce((label, token, index) => {
    const previous = tokens[index - 1];
    if (previous === undefined) return formatToken(token);
    if (isVersion(token) && isVersion(previous)) return `${label}.${token}`;
    if (isVersion(token) && ACRONYMS.has(previous.toLowerCase()))
      return `${label}-${token}`;
    return `${label} ${formatToken(token)}`;
  }, '');
}

/**
 * The model a harness's `default` choice stands for. Claude Code lists
 * `default` first and names the model it resolves to in the description
 * ("Opus 4.8", `claude-opus-4-8`, or, from older SDKs, "Use the default
 * model (currently Sonnet 4.5) · …"). A `default` whose runtime gave it its
 * own name (Cursor's "Auto") keeps that name.
 */
function defaultModelName(
  id: string,
  name: string | undefined,
  description: string | null | undefined
): string | undefined {
  if (id.trim().replace(/^[\w.-]+\//, '') !== 'default') return undefined;
  const reported = name?.trim();
  if (reported && reported !== id.trim() && !/^default\b/i.test(reported))
    return undefined;
  const text = description?.trim();
  if (!text) return undefined;
  const lead = (
    /\bcurrently ((?:[^()·]|\([^()]*\))+)/i.exec(text)?.[1] ??
    text.split(' · ')[0]
  )?.trim();
  // "Opus 5 with 1M context" names Opus 5; the rest is about the listing.
  const resolved = lead?.replace(/\s+with\b.*$/i, '');
  if (!resolved || /^default\b/i.test(resolved)) return undefined;
  return resolved;
}

const VERSIONED = /\d+(?:\.\d+)*/;

/**
 * The release a versionless listing stands for, read from its description.
 * Claude Code lists aliases the harness keeps on the newest release (`opus`,
 * `sonnet`, `opus[1m]`) and versionless names ("Fable"), and opens each
 * description with the model it runs now ("Opus 5 with 1M context · …",
 * "Haiku 4.5 · …"). Such a listing reads as "Opus 5 (1M context)", keeping
 * any parenthetical its name had. `undefined` when the name already has a
 * version or the description does not open with the same name and one.
 */
function describedModelName(
  id: string,
  name: string | undefined,
  description: string | null | undefined
): string | undefined {
  const lead = description?.split(' · ')[0]?.trim();
  if (!lead) return undefined;
  const reported = name?.trim();
  const base = reported && reported !== id.trim() ? reported : undefined;
  const label = base ?? humanizeModelId(id.replace(/\[[^\]]*\]/g, ''));
  const core = label.replace(/\s*\([^)]*\)\s*$/, '').trim();
  // A vendor word alone ("Claude") is no model's name.
  if (!core || VERSIONED.test(core) || /^claude$/i.test(core)) return undefined;
  const escaped = core.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const version = new RegExp(
    `^${escaped}[\\s-]+(\\d+(?:\\.\\d+)*)\\b`,
    'i'
  ).exec(lead)?.[1];
  if (!version) return undefined;
  const suffix = label.slice(core.length).trim();
  return [core, version, suffix].filter(Boolean).join(' ');
}

/**
 * What to call a model: the house name when the app knows the id, otherwise
 * the runtime's own display name, otherwise the id read as a name. `name` is
 * ignored when it is just the id again, which is how a runtime says it has
 * no name for the model. A runtime's `default` choice reads as the model its
 * `description` names, "Opus 4.8 (default)", and a versionless alias as the
 * release its description names, "Opus 5 (1M context)".
 */
export function modelLabel(
  id: string | undefined,
  name?: string,
  description?: string | null
): string {
  if (!id) return 'Model';
  const resolvedDefault = defaultModelName(id, name, description);
  if (resolvedDefault) {
    // A slug is read as a name; a name ("Opus 5 (1M context)") is kept.
    const resolvedName =
      /\s/.test(resolvedDefault) && /[A-Z]/.test(resolvedDefault)
        ? resolvedDefault.replace(/^Claude /, '')
        : modelLabel(resolvedDefault, resolvedDefault);
    return `${resolvedName} (default)`;
  }
  const pretty =
    MODEL_PRETTYNAME[id as Model] ??
    MODEL_PRETTYNAME[`anthropic/${id}` as Model] ??
    HARNESS_PRETTYNAME[id.replace(/^[\w.-]+\//, '')];
  if (pretty) return pretty;
  const reported = describedModelName(id, name, description) ?? name?.trim();
  if (reported && reported !== id.trim())
    return reported
      .replace(/^(anthropic|openai|google|fireworks)\//, '')
      .replace(/^Claude /, '');
  return humanizeModelId(id);
}

/** {@link modelLabel} for a model picked from a runtime's own catalog. */
export function catalogModelLabel(
  id: string | undefined,
  options: readonly {
    id: string;
    name?: string;
    description?: string | null;
  }[]
): string {
  const option = id
    ? options.find((candidate) => candidate.id === id)
    : undefined;
  return modelLabel(id, option?.name, option?.description);
}

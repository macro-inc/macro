/**
 * Model release channels for agent sessions. A channel is a line of models
 * (Opus, Sonnet, GPT Astra, ...) that a selection can follow to its newest
 * version instead of staying on whichever version was picked.
 *
 * The registry only says which channels exist. Membership and versions are
 * read from each harness's live catalog, so a new release (GPT-6.1 Astra,
 * Opus 6) joins its channel with no code change.
 *
 * A selection is a plain string so every field that carries a model id today
 * can carry it: `channel:<id>` follows the channel, anything else is a
 * concrete model id (a pin). Only concrete ids leave the browser; resolve a
 * selection against the catalog with {@link resolveSelection} before sending.
 * A channel row shows its newest model's name and logo with no channel tag.
 */

import { modelIdTokens, modelLabel } from './model-label';

export type ModelChannelId =
  | 'opus'
  | 'sonnet'
  | 'haiku'
  | 'fable'
  | 'astra'
  | 'sol'
  | 'terra'
  | 'luna'
  | 'hydrogen'
  | 'neon'
  | 'carbon';

export type ModelChannel = {
  id: ModelChannelId;
  /** The word that names the line in model ids and names. */
  keyword: string;
  provider: 'anthropic' | 'openai' | 'google';
};

/**
 * Every channel, in the order the selector suggests them. Suggested shows at
 * most five, so the flagship lines come first and the small ones last.
 */
export const MODEL_CHANNELS: readonly ModelChannel[] = [
  { id: 'opus', keyword: 'opus', provider: 'anthropic' },
  { id: 'sonnet', keyword: 'sonnet', provider: 'anthropic' },
  { id: 'astra', keyword: 'astra', provider: 'openai' },
  { id: 'sol', keyword: 'sol', provider: 'openai' },
  { id: 'hydrogen', keyword: 'hydrogen', provider: 'google' },
  { id: 'fable', keyword: 'fable', provider: 'anthropic' },
  { id: 'haiku', keyword: 'haiku', provider: 'anthropic' },
  { id: 'terra', keyword: 'terra', provider: 'openai' },
  { id: 'luna', keyword: 'luna', provider: 'openai' },
  { id: 'neon', keyword: 'neon', provider: 'google' },
  { id: 'carbon', keyword: 'carbon', provider: 'google' },
];

/**
 * A model as any catalog lists it: the selector's options carry a display
 * `label`, a harness's raw options a `name` and `description`.
 */
export type ChannelModelOption = {
  id: string;
  label?: string;
  name?: string;
  description?: string | null;
};

export type ChannelMembership = {
  channel: ModelChannel;
  /**
   * The release as numbers (`[6, 1]` for GPT-6.1 Astra). Absent for a
   * harness alias such as Claude Code's `opus`, which the harness itself
   * keeps on the newest release.
   */
  version?: readonly number[];
  /** A long-context listing of the same release (`opus[1m]`, "(1M context)"). */
  extendedContext: boolean;
};

/** Vendor and family words that may surround a channel keyword. */
const PROVIDER_WORDS = new Set([
  'claude',
  'gpt',
  'gemini',
  'openai',
  'anthropic',
  'google',
]);

const VERSION = /^\d+(\.\d+)*$/;

/** `[1m]` on an id, "(1M context)" in a name. */
const CONTEXT_SUFFIX = /\[\s*\d+\s*[km]\s*\]|\(\s*\d+\s*[km]\s+context\s*\)/gi;
const HAS_CONTEXT_SUFFIX = new RegExp(CONTEXT_SUFFIX.source, 'i');

type Reading =
  | { kind: 'none' }
  | { kind: 'variant' }
  | { kind: 'member'; channel: ModelChannel; version?: readonly number[] };

/**
 * Reads one spelling of a model (its id or its name). It is a channel member
 * when the channel's keyword is a whole word and every other word is a vendor
 * word or the one version. Any other word (`fast`, `thinking`, `mini`,
 * `codex`, "default") makes it a variant: still selectable as itself,
 * but never the channel's latest.
 */
function readTokens(tokens: readonly string[]): Reading {
  // Split version parts ("5", "5" in claude-opus-5-5) rejoin as one version.
  const words: string[] = [];
  for (const token of tokens) {
    const previous = words.at(-1);
    if (
      previous !== undefined &&
      VERSION.test(previous) &&
      /^\d+$/.test(token)
    ) {
      words[words.length - 1] = `${previous}.${token}`;
    } else {
      words.push(token);
    }
  }

  const channels = MODEL_CHANNELS.filter((channel) =>
    words.includes(channel.keyword)
  );
  if (channels.length === 0) return { kind: 'none' };
  const [channel] = channels;
  if (channels.length > 1 || channel === undefined) return { kind: 'variant' };

  const versions = words.filter((word) => VERSION.test(word));
  const others = words.filter(
    (word) =>
      word !== channel.keyword &&
      !VERSION.test(word) &&
      !PROVIDER_WORDS.has(word)
  );
  if (versions.length > 1 || others.length > 0) return { kind: 'variant' };

  const [version] = versions;
  return {
    kind: 'member',
    channel,
    version: version?.split('.').map(Number),
  };
}

function labelTokens(label: string): string[] {
  return label
    .toLowerCase()
    .replace(CONTEXT_SUFFIX, ' ')
    .split(/[\s/_()·,-]+/)
    .filter(Boolean);
}

function idTokens(id: string): string[] {
  return modelIdTokens(id.toLowerCase().replace(CONTEXT_SUFFIX, ' '));
}

/**
 * The channel a model belongs to, read from both its display name and its
 * id. Either spelling showing a variant word rules it out. The version comes
 * from the name, falling back to the id. A harness alias (an id that is just
 * the keyword, such as Claude Code's `opus` or `opus[1m]`) has no version,
 * whatever its name says. Returns `undefined` for models outside every channel.
 */
export function channelOf(
  option: ChannelModelOption
): ChannelMembership | undefined {
  const label =
    option.label ?? modelLabel(option.id, option.name, option.description);
  const fromLabel = readTokens(labelTokens(label));
  const fromId = readTokens(idTokens(option.id));
  if (fromLabel.kind === 'variant' || fromId.kind === 'variant')
    return undefined;

  const member =
    fromLabel.kind === 'member'
      ? fromLabel
      : fromId.kind === 'member'
        ? fromId
        : undefined;
  if (!member) return undefined;
  if (fromId.kind === 'member' && fromId.channel !== member.channel)
    return undefined;

  const idVersion = fromId.kind === 'member' ? fromId.version : undefined;
  // An alias's name may say which release it runs today ("Opus 5"), but the
  // harness moves it on, so it stays versionless and stands for the channel.
  const alias = idTokens(option.id).join(' ') === member.channel.keyword;
  const extendedContext =
    HAS_CONTEXT_SUFFIX.test(option.id) || HAS_CONTEXT_SUFFIX.test(label);
  return {
    channel: member.channel,
    version: alias ? undefined : (member.version ?? idVersion),
    extendedContext,
  };
}

function compareVersions(a: readonly number[], b: readonly number[]): number {
  for (let index = 0; index < Math.max(a.length, b.length); index++) {
    const difference = (a[index] ?? 0) - (b[index] ?? 0);
    if (difference !== 0) return difference;
  }
  return 0;
}

/**
 * The model a channel stands for in this catalog. A harness alias wins,
 * because the harness keeps it current itself; otherwise the highest
 * version. Ties prefer the plain listing over a long-context one, then
 * catalog order. `undefined` when the catalog has no member.
 */
export function latestInChannel<T extends ChannelModelOption>(
  channel: ModelChannelId,
  catalog: readonly T[]
): T | undefined {
  let latest: { option: T; membership: ChannelMembership } | undefined;
  for (const option of catalog) {
    const membership = channelOf(option);
    if (membership?.channel.id !== channel) continue;
    if (!latest || isNewer(membership, latest.membership))
      latest = { option, membership };
  }
  return latest?.option;
}

/** Whether `a` should stand for its channel over `b`, which came first. */
function isNewer(a: ChannelMembership, b: ChannelMembership): boolean {
  if (!a.version || !b.version) {
    if (a.version) return false;
    if (b.version) return true;
  } else {
    const difference = compareVersions(a.version, b.version);
    if (difference !== 0) return difference > 0;
  }
  return b.extendedContext && !a.extendedContext;
}

/** Each channel this catalog has a member of, with its latest model, in registry order. */
export function channelChoices<T extends ChannelModelOption>(
  catalog: readonly T[]
): { channel: ModelChannel; latest: T }[] {
  return MODEL_CHANNELS.flatMap((channel) => {
    const latest = latestInChannel(channel.id, catalog);
    return latest ? [{ channel, latest }] : [];
  });
}

/** A model choice: `channel:<id>` follows a channel, anything else is a model id. */
export type ModelSelection = string;

const CHANNEL_PREFIX = 'channel:';

export function channelRef(channel: ModelChannelId): ModelSelection {
  return `${CHANNEL_PREFIX}${channel}`;
}

export function isChannelRef(selection: string | undefined): boolean {
  return selection?.startsWith(CHANNEL_PREFIX) ?? false;
}

/**
 * What a selection names. A channel ref for a channel this build does not
 * know (one since removed from the registry) is `undefined`.
 */
export function parseSelection(
  selection: ModelSelection
):
  | { kind: 'channel'; channel: ModelChannel }
  | { kind: 'model'; id: string }
  | undefined {
  if (!isChannelRef(selection)) return { kind: 'model', id: selection };
  const id = selection.slice(CHANNEL_PREFIX.length);
  const channel = MODEL_CHANNELS.find((candidate) => candidate.id === id);
  return channel ? { kind: 'channel', channel } : undefined;
}

/** The channel a selection follows, for telemetry and checkmarks. */
export function selectionChannel(
  selection: ModelSelection | undefined
): ModelChannelId | undefined {
  if (selection === undefined) return undefined;
  const parsed = parseSelection(selection);
  return parsed?.kind === 'channel' ? parsed.channel.id : undefined;
}

/**
 * The concrete model id to send for a selection: a channel's latest member in
 * this catalog, or the pinned id unchanged. `undefined` for a channel with no
 * member here (or an unknown channel), which callers treat as no choice.
 */
export function resolveSelection(
  selection: ModelSelection | undefined,
  catalog: readonly ChannelModelOption[]
): string | undefined {
  if (selection === undefined) return undefined;
  const parsed = parseSelection(selection);
  if (!parsed) return undefined;
  if (parsed.kind === 'model') return parsed.id;
  return latestInChannel(parsed.channel.id, catalog)?.id;
}

/**
 * How a model nobody picked in this selector (a running session's, a
 * default) reads as a selection: its channel while it is that channel's
 * latest in this catalog, else itself. An older release stays itself, so
 * the channel's row can offer the newer one.
 */
export function selectionForModel(
  model: string,
  catalog: readonly ChannelModelOption[]
): ModelSelection {
  const option = catalog.find((candidate) => candidate.id === model) ?? {
    id: model,
  };
  const membership = channelOf(option);
  if (!membership) return model;
  return latestInChannel(membership.channel.id, catalog)?.id === model
    ? channelRef(membership.channel.id)
    : model;
}

/**
 * A model id saved before channels existed, as a selection. Nobody could pin
 * a version then, so an id from any release of a channel follows that
 * channel; every other id stays as it was.
 */
export function upgradeLegacySelection(id: string): ModelSelection {
  const membership = channelOf({ id });
  return membership ? channelRef(membership.channel.id) : id;
}

/**
 * Guard for the places a model id leaves the browser (session create,
 * `setModel`): the backend only knows concrete ids.
 */
export function assertConcreteModel<T extends string | undefined>(model: T): T {
  if (isChannelRef(model))
    throw new Error(
      `Model selection ${model} must be resolved to a model id before it is sent`
    );
  return model;
}

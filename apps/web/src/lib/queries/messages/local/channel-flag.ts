import { analytics } from '@app/lib/analytics';
import {
  enableChannelLocalSync,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import type { CacheHost } from '@graphql-cache/index';
import {
  getGraphqlSoupCacheHost,
  getKeptGraphqlCacheHost,
  graphqlCacheEnabled,
} from '@service-storage/graphql-soup';

// Hosts whose native engine predates channel timelines stay on REST.
const unsupportedHosts = new WeakSet<CacheHost>();
// A host answers nothing until its engine has started, and a failing start can
// take minutes to give up, so only a host that has answered gets waited on.
const answeredHosts = new WeakSet<CacheHost>();
// Hosts whose database has been away: they stay the channels' host while the
// session proves them readable again.
const pausedHosts = new WeakSet<CacheHost>();

/**
 * How long a host that has not answered a channel read yet gets before the
 * channel's first page is read from the server instead.
 */
export const CHANNEL_CACHE_HEAD_START_MS = 1_000;

/** The read's result if it settles within `ms`, else `not-ready`. */
export async function withinCacheHeadStart<T>(
  read: PromiseLike<T>,
  ms: number
): Promise<T | 'not-ready'> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const headStart = new Promise<'not-ready'>((resolve) => {
    timer = setTimeout(() => resolve('not-ready'), ms);
  });
  try {
    return await Promise.race([read, headStart]);
  } finally {
    clearTimeout(timer);
  }
}

export function markChannelCacheUnsupported(host: CacheHost): void {
  unsupportedHosts.add(host);
}

export function markChannelCacheAnswered(host: CacheHost): void {
  answeredHosts.add(host);
}

export function markChannelCachePaused(host: CacheHost): void {
  pausedHosts.add(host);
}

/**
 * Whether a host can serve channel timelines, as far as it has answered: one
 * whose database is away for now still can.
 */
function channelCacheSupported(host: CacheHost): boolean {
  if (host.disabled && !host.paused) return false;
  return !unsupportedHosts.has(host);
}

/**
 * The session's host for channels, whether or not its flag is on. A host whose
 * database is away stays it, as does one that served, or was away, and is
 * being proven readable again: its queue keeps the writes, which must not go
 * around it, and the server fills what it cannot read. One that did neither is
 * not waited on while the session restarts it.
 */
export function sessionChannelHost(): CacheHost | undefined {
  const serving = graphqlCacheEnabled() ? getGraphqlSoupCacheHost() : undefined;
  const host = serving ?? getKeptGraphqlCacheHost();
  if (!host || !channelCacheSupported(host)) return undefined;
  const kept = host.paused || answeredHosts.has(host) || pausedHosts.has(host);
  return serving || kept ? host : undefined;
}

/**
 * Whether pushed channel changes go to this host. One still being proven
 * readable takes them too: nothing subscribes again once it is.
 */
export function followsChannelChanges(host: CacheHost): boolean {
  return (
    getKeptGraphqlCacheHost() === host &&
    channelCacheSupported(host) &&
    isFeatureEnabled(enableChannelLocalSync)
  );
}

export function channelCacheAnswered(host: CacheHost): boolean {
  return answeredHosts.has(host);
}

/**
 * The cache host serving channel reads and writes, or `undefined` when
 * channels stay on REST: `enable-channel-local-sync` is off or not answered
 * yet, the cache is gone, or the native engine cannot serve channel
 * timelines.
 */
export function channelCacheHost(): CacheHost | undefined {
  // No host is the common REST case and needs no flag read.
  const host = sessionChannelHost();
  if (!host || !isFeatureEnabled(enableChannelLocalSync)) return undefined;
  return host;
}

/** The host for a parent's messages: only channels read from the device. */
export function channelCacheHostFor(parent: {
  type: string;
  id: string;
}): CacheHost | undefined {
  if (parent.type !== 'channel' || restReaders.has(parent.id)) return undefined;
  return channelCacheHost();
}

/** Views on screen that read a channel over REST, by channel. */
const restReaders = new Map<string, number>();

/**
 * Keeps a channel's writes on REST until the returned call. A view opened
 * before the flag turned on stays on REST, where only a REST write shows
 * before the server has it.
 */
export function keepChannelOnRest(channelId: string): () => void {
  restReaders.set(channelId, (restReaders.get(channelId) ?? 0) + 1);
  return () => {
    const rest = (restReaders.get(channelId) ?? 1) - 1;
    if (rest > 0) restReaders.set(channelId, rest);
    else restReaders.delete(channelId);
  };
}

/** Calls `listener` each time feature flags load or change. */
export function onChannelFlagsChanged(listener: () => void): () => void {
  return analytics.posthog.onFeatureFlags(() => listener());
}

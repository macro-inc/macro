import {
  type CacheAuthority,
  CacheAuthoritySchema,
} from './authority.generated';
import { getOrCreateCacheScope } from './scope';

// Owners issue fresh UUIDv7 generations. Nil is valid on the wire, but can never
// match an owner: omitted generations retain the deployed native legacy API.
export const UNKNOWN_CACHE_GENERATION = '00000000-0000-0000-0000-000000000000';
const MIRROR_KEY = 'graphql-cache:authority-hint:v1';

/** A startup hint only. Cross-window storage propagation is asynchronous. */
export function readGenerationMirror(
  identity = getOrCreateCacheScope()
): CacheAuthority | undefined {
  try {
    const parsed = CacheAuthoritySchema.safeParse(
      JSON.parse(localStorage.getItem(MIRROR_KEY) ?? 'null')
    );
    if (
      parsed.success &&
      parsed.data.identity === identity &&
      /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(parsed.data.generation)
    )
      return parsed.data;
  } catch {
    // Inaccessible storage costs recovery, never permission or startup time.
  }
}

/** Only validated owner observations update the next page's initial hint. */
export function rememberGeneration(authority: CacheAuthority): void {
  try {
    localStorage.setItem(MIRROR_KEY, JSON.stringify(authority));
  } catch {
    // The shared owner's exact comparison remains authoritative.
  }
}

export const startupAuthorityHint = readGenerationMirror();

/**
 * Whether the first owner observation of a page retires everything cached: only
 * when the owner holds another account than `hint`, the mirror the page read as
 * it started.
 */
export function initialCacheRetirement(
  hint: CacheAuthority | undefined,
  owner: CacheAuthority
): 'session' | undefined {
  // A mirror lags the owner by one observation when its page unloads first.
  // Within one generation the owner only fills an empty account (the first
  // bind); every other account change issues a new generation. So an empty
  // mirrored account at the owner's generation is the same session.
  const filledSince =
    hint?.account === null && hint.generation === owner.generation;
  if (
    hint &&
    (hint.identity !== owner.identity ||
      (hint.account !== owner.account && !filledSince))
  )
    return 'session';
  return undefined;
}

import {
  enableNamedContactSearch,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import type { IUser } from '@core/user/types';
import { normalizeNameText, startsWordsOf } from '@core/util/name-match-score';
import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import type { CacheHost } from '@graphql-cache/host/types';
import {
  PEOPLE_MIN_POLICY_VERSION,
  PEOPLE_POLICY_VERSION,
  type PeopleSearch,
  type PeopleSearchResult,
} from '@graphql-cache/people/generated';
import type { PeopleCache } from '@graphql-cache/people/host';
import {
  isStaleHydrationScopeError,
  MAX_RECORD_SELECTION_PAGE_SIZE,
} from '@graphql-cache/protocol';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type ContactDirectoryFieldsFragment,
  ContactDirectoryFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import {
  fetchContactDirectoryByIds,
  fetchContactDirectoryPage,
  fetchContactNamedPeople,
  fetchContactReferencePage,
} from '@service-storage/graphql-contacts';
import { hashKey } from '@tanstack/solid-query';
import { loadContactCheckpoint } from './backfill';
import {
  assertContactCacheScope,
  ContactDirectoryScopeError,
  readContactCacheScope,
} from './cache-scope';
import { contactRecordKey } from './contact-key';
import { canonicalContactUserId } from './contact-user-id';
import {
  knownPeoplePolicy,
  LIST_ORDER_POLICY_VERSION,
  recordPeoplePolicy,
  UNIFIED_PEOPLE_POLICY_VERSION,
} from './host-policy';
import type { ContactListPriority } from './list-priority';
import { CONTACT_WINDOW_SIZE } from './window-size';

export { ContactDirectoryScopeError } from './cache-scope';

/** Offline without a usable local cache; hydration or context publication can
 * make a later local read available. */
export class ContactDirectoryUnavailableError extends Error {
  constructor() {
    super(
      'Local contact search is unavailable; wait for synchronization or retry'
    );
  }
}

export type ContactDirectoryCursor =
  | {
      source: 'people';
      userId: string;
      query: string;
      generation: string;
      after: string;
      policyKey: string;
    }
  | {
      source: 'server';
      userId: string;
      query: string;
      after: string;
      policyKey: string;
      /** Continues a window the server listed because the cache was late. */
      localLate?: boolean;
    };
export type ContactPeoplePolicy = Pick<
  PeopleSearch,
  | 'mode'
  | 'excluded'
  | 'onlyListed'
  | 'affinityProfile'
  | 'matchLocalPart'
  | 'excludeAutomated'
> & {
  /** Orders people by contact list; see `PeopleSearch.listPriority`. On
   * policy 8 the group decides before exact over word-prefix among names that
   * start with the query; policy 7 hosts rank within each name stage, and
   * their windows are kept as they come. Only a host on policy 7 or later
   * reads it: older hosts keep their order, and `onlyListed` drops nobody
   * there. */
  listPriority?: ContactListPriority;
};
export type RankedPerson = Extract<
  PeopleSearchResult,
  { kind: 'page' }
>['people'][number];
export type ContactDirectoryRequest = {
  query: string;
  limit?: number;
  cursor?: ContactDirectoryCursor;
  policy?: ContactPeoplePolicy;
  /** How long a first page waits for the local cache before the server is
   * read instead. Without it the read waits for the cache however long it
   * takes. */
  localBudgetMs?: number;
  /** Members of the viewer's team. The server does not rank its pages, so a
   * server page reads the teammates a typed search names, up to 500 of them,
   * and lists them among the first rows. */
  teammates?: readonly string[];
  /** Frequently emailed recipients (ordered by descending frecency), read by
   * ID for the first page of a typed search when an `affinityProfile` is set
   * and the page comes from the server or from a host before people policy 9,
   * neither of which ranks by correspondence. */
  emailRecipients?: readonly string[];
};
export type ContactDirectoryPage = {
  users: IUser[];
  people?: RankedPerson[];
  /** On the first page of a typed search that the server, or a host before
   * people policy 9 answering a Mail search, did not rank: the listed people
   * the text names, who lead `users`. `exactLocalPart` (when `matchLocalPart` is true) by
   * exact address local part; `exact` by whole name, first name or address;
   * `wordStart` by a word of their name starting with each typed word, or by
   * their address/local part starting with the typed text; `contains` by
   * literal name substring so name-contains stays ahead of address-only hits. */
  named?: {
    exactLocalPart?: string[];
    exact: string[];
    wordStart: string[];
    contains?: string[];
  };
  query: string;
  source: 'cache' | 'server';
  sync: 'cold' | 'partial' | 'snapshot' | 'unavailable';
  offline: boolean;
  /** The server answered because the cache did not within the request's
   * budget; the cache may still be usable for a later read. */
  localLate?: boolean;
  nextCursor: ContactDirectoryCursor | null;
};
export type ContactDirectoryHost = Pick<
  CacheHost,
  | 'people'
  | 'clientId'
  | 'disabled'
  | 'currentStorageGeneration'
  | 'readQuery'
  | 'readRecordsByKeys'
>;

/** Already-resolved scalar labels, not entries in the global display-name store. */
export function contactToUser(contact: ContactDirectoryFieldsFragment): IUser {
  return {
    id: contact.userId,
    email: contact.email,
    name: contact.name ?? (contact.email.split('@')[0] || contact.email),
  };
}

const CONTACT_SELECTION = selectRecords(ContactDirectoryFieldsFragmentDoc);

/** The directory's people among canonical `ids`, read from the cache by key,
 * in the order the cache answers. A record keyed for someone else, or a
 * context-only stub, is not a contact. */
export async function readCachedContacts(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  viewer: string,
  ids: readonly string[],
  options: Parameters<typeof readRecordsByKeys>[3] = {}
): Promise<IUser[]> {
  const keysById = new Map(ids.map((id) => [id, contactRecordKey(viewer, id)]));
  const selected = await readRecordsByKeys(
    host,
    CONTACT_SELECTION,
    [...keysById.values()],
    options
  );
  return selected.records.flatMap(({ recordKey, record }) =>
    keysById.get(record.userId) === recordKey &&
    recordKey === `GraphqlContact:${record.id}`
      ? [contactToUser(record)]
      : []
  );
}

/** Interactive suggestions read the local indexed projection; incomplete
 * hydration is an explicit partial window. Only when this tab has no usable
 * local cache, and is online, do they read bounded server pages instead. */
export async function readContactDirectory(
  viewer: string,
  host: ContactDirectoryHost | undefined,
  request: ContactDirectoryRequest,
  signal: AbortSignal,
  online = typeof navigator === 'undefined' || navigator.onLine
): Promise<ContactDirectoryPage> {
  return Telemetry.span('contacts.read_window', async (span) => {
    signal.throwIfAborted();
    const limit = request.limit ?? CONTACT_WINDOW_SIZE;
    const policy: ContactPeoplePolicy = request.policy ?? {
      mode: 'property',
      excluded: [],
    };
    if (!viewer || !isBoundedWindow(request.query, limit, policy))
      throw new Error('Invalid contact window');
    const policyKey = hashKey([policy]);
    if (
      request.cursor &&
      (request.cursor.userId !== viewer ||
        request.cursor.query !== request.query ||
        request.cursor.policyKey !== policyKey)
    )
      throw new ContactDirectoryScopeError();
    span.setAttr('contacts.query_length', request.query.length);
    span.setAttr('contacts.limit', limit);
    span.setAttr('contacts.mode', policy.mode);
    // Pickers read further pages by themselves as their lists scroll.
    span.setAttr('contacts.continuation', !!request.cursor);
    const input = {
      viewer,
      request,
      policy,
      policyKey,
      limit,
      signal,
      online,
      span,
    };
    // A server continuation keeps paging the server; a cache change or a new
    // query restarts the window, which then tries the local cache first.
    const local =
      request.cursor?.source === 'server'
        ? undefined
        : await readLocalWithinBudget(host, input);
    const cacheLate = local === 'late' || local === 'failed';
    if (cacheLate) span.setAttr('contacts.local', local);
    if (!local && !online) throw new ContactDirectoryUnavailableError();
    // The read may have been superseded while it waited for the cache.
    signal.throwIfAborted();
    const page =
      local && !cacheLate
        ? local
        : await readLateAwareServerWindow(input, cacheLate);
    span.setAttr('contacts.source', page.source);
    span.setAttr('contacts.sync', page.sync);
    span.setAttr('contacts.result_count', page.users.length);
    return page;
  });
}

/** Whether a request fits the transport's input bounds. */
function isBoundedWindow(
  query: string,
  limit: number,
  policy: ContactPeoplePolicy
): boolean {
  const bytes = (value: string) => new TextEncoder().encode(value).length;
  return (
    Number.isInteger(limit) &&
    limit >= 1 &&
    limit <= 500 &&
    bytes(query) <= 512 &&
    policy.excluded.length <= 500 &&
    policy.excluded.every((id) => bytes(id) <= 1024) &&
    isBoundedListPriority(policy.listPriority ?? [], bytes)
  );
}

/** The cache-core host's bounds for a list order (`people.rs`): it refuses
 * the whole search past them. */
const MAX_LIST_GROUPS = 16;
const MAX_LIST_KEYS = 64;
const MAX_LIST_KEY_BYTES = 128;

function isBoundedListPriority(
  groups: ContactListPriority,
  bytes: (value: string) => number
): boolean {
  const keys = groups.flat();
  return (
    groups.length <= MAX_LIST_GROUPS &&
    keys.length <= MAX_LIST_KEYS &&
    keys.every((key) => key.length > 0 && bytes(key) <= MAX_LIST_KEY_BYTES)
  );
}

/** Typed text, normalized, with the person it identifies when it is a whole
 * address or user ID. */
type TypedText = { text: string; identity?: string };

function typedText(query: string): TypedText {
  const text = normalizeNameText(query);
  if (!text.includes('@')) return { text };
  const id = text.startsWith('macro|') ? text : `macro|${text}`;
  return { text, identity: canonicalContactUserId(id) };
}

/** How typed text names a person, as the leading stages of the local ranking
 * decide it: a whole address by the one person it identifies, part of an
 * address by the addresses it starts, when `matchLocalPart` is true an exact or
 * prefix match on the address local part without `@`, a name by the whole name
 * or first name it equals, or by starting a word of the name with each typed word. */
function namedBy(
  { text, identity }: TypedText,
  user: IUser,
  matchLocalPart: boolean
): 'exactLocalPart' | 'exact' | 'wordStart' | undefined {
  // No text names nobody, whatever a blank name would equal.
  if (!text) return undefined;
  if (identity) return user.id.toLowerCase() === identity ? 'exact' : undefined;

  if (text.includes('@'))
    return user.email.toLowerCase().startsWith(text) ? 'wordStart' : undefined;

  const singleTerm = !text.includes(' ');
  const localPart = matchLocalPart
    ? (user.email.toLowerCase().split('@')[0] ?? '')
    : '';
  if (matchLocalPart && singleTerm && localPart === text)
    return 'exactLocalPart';

  const name = normalizeNameText(user.name);
  const firstName = singleTerm && !name.includes(',');
  if (name === text || (firstName && name.split(' ')[0] === text))
    return 'exact';
  // Punctuation alone holds no word, and no words start every name.
  if (
    /[\p{Alphabetic}\p{Number}]/u.test(text) &&
    startsWordsOf(user.name, text)
  )
    return 'wordStart';
  if (matchLocalPart && singleTerm && localPart.startsWith(text))
    return 'wordStart';
  return undefined;
}

/** Whether every typed word appears inside the person's normalized name,
 * matching `cache-core`'s `NameStage::Contains` tier so server fallback keeps
 * name-contains matches ahead of address-only matches. */
function containsNameTerms(
  { text, identity }: TypedText,
  user: IUser
): boolean {
  if (!text || identity || text.includes('@')) return false;
  const name = normalizeNameText(user.name);
  if (!name) return false;
  const terms = text.split(' ').filter(Boolean);
  return terms.length > 0 && terms.every((term) => name.includes(term));
}

function emailIdMatchesTyped(typed: TypedText, userId: string): boolean {
  const email = userId.replace(/^macro\|/, '').toLowerCase();
  if (!email) return false;
  if (typed.text.includes('@')) return email.startsWith(typed.text);
  if (typed.text.includes(' ')) return false;
  const localPart = email.split('@')[0] ?? '';
  return localPart.startsWith(typed.text);
}

/** Bounds the server-fallback `contactsByUserIds` lookup to `MAX_NAMED_LOOKUP`
 * while keeping scored email recipients from starving teammates: local-part /
 * address matches from `emailRecipients` enter first, teammates keep at least
 * half of the lookup budget reserved, and remaining slots fill with top scored
 * correspondents and any overflow teammates. */
function selectNamedLookupIds(
  typed: TypedText,
  policy: ContactPeoplePolicy,
  emailRecipients: readonly string[] | undefined,
  teammates: readonly string[] | undefined
): string[] {
  const lookupIds = new Set<string>();
  const addId = (raw: string, cap = MAX_NAMED_LOOKUP) => {
    const supported = canonicalContactUserId(raw);
    if (supported && lookupIds.size < cap) lookupIds.add(supported);
  };
  if (typed.identity) {
    addId(typed.identity);
    return [...lookupIds];
  }
  const teamIds = teammates ?? [];
  const scoredIds =
    policy.affinityProfile != null ? (emailRecipients ?? []) : [];
  if (!scoredIds.length) {
    for (const id of teamIds) addId(id);
    return [...lookupIds];
  }
  const reservedForTeammates = Math.min(
    teamIds.length,
    Math.floor(MAX_NAMED_LOOKUP / 2)
  );
  const matchingScoredCap = MAX_NAMED_LOOKUP - reservedForTeammates;
  const otherScored: string[] = [];
  for (const id of scoredIds) {
    const supported = canonicalContactUserId(id);
    if (!supported) continue;
    if (emailIdMatchesTyped(typed, supported)) {
      if (lookupIds.size < matchingScoredCap) lookupIds.add(supported);
      else otherScored.push(supported);
    } else {
      otherScored.push(supported);
    }
  }
  const teamCap = Math.min(
    MAX_NAMED_LOOKUP,
    lookupIds.size + reservedForTeammates
  );
  for (const id of teamIds) addId(id, teamCap);
  for (const id of otherScored) addId(id, MAX_NAMED_LOOKUP);
  for (const id of teamIds) addId(id, MAX_NAMED_LOOKUP);
  return [...lookupIds];
}

/** How far contact hydration has progressed for this storage generation. */
function localSync(
  viewer: string,
  generation: string,
  resultCount: number
): ContactDirectoryPage['sync'] {
  const checkpoint = loadContactCheckpoint(viewer, generation);
  if (checkpoint.completedAt !== null) return 'snapshot';
  return checkpoint.pages || resultCount ? 'partial' : 'cold';
}

type WindowInput = {
  viewer: string;
  request: ContactDirectoryRequest;
  policy: ContactPeoplePolicy;
  policyKey: string;
  limit: number;
  signal: AbortSignal;
  online: boolean;
  span: Span;
};

/** The local window, unless a first page with a budget gets no answer from
 * the cache in time: a busy cache, or one changing owner, can hold a read for
 * many seconds or fail it, and the caller reads the server instead. The
 * abandoned read still finishes in the engine. */
async function readLocalWithinBudget(
  host: ContactDirectoryHost | undefined,
  input: WindowInput
): Promise<ContactDirectoryPage | undefined | 'late' | 'failed'> {
  // Offline there is no server to read instead, so the cache is waited for.
  const budget = input.request.localBudgetMs;
  if (budget === undefined || input.request.cursor || !input.online)
    return readLocalWindow(host, input);

  const settle = async () => {
    try {
      return { page: await readLocalWindow(host, input) };
    } catch (error) {
      return { error };
    }
  };
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<'late'>((resolve) => {
    timer = setTimeout(() => resolve('late'), budget);
  });
  const first = await Promise.race([settle(), late]);
  clearTimeout(timer);
  if (first === 'late') return 'late';
  if (!('error' in first)) return first.page;
  // A continuation or scope mismatch, and a superseded read, are not the
  // cache failing to answer.
  if (first.error instanceof ContactDirectoryScopeError || input.signal.aborted)
    throw first.error;
  return 'failed';
}

/** The list fields of a people search, present only when a policy sets them. */
type ListOrder = Pick<PeopleSearch, 'listPriority' | 'onlyListed'>;

function listOrder(policy: ContactPeoplePolicy): ListOrder | undefined {
  const groups = policy.listPriority ?? [];
  if (!groups.length && !policy.onlyListed) return undefined;
  return {
    ...(groups.length
      ? { listPriority: groups.map((group) => [...group]) }
      : {}),
    ...(policy.onlyListed ? { onlyListed: true } : {}),
  };
}

type Policy9Options = Pick<
  PeopleSearch,
  'affinityProfile' | 'matchLocalPart' | 'excludeAutomated'
>;

function policy9Options(
  policy: ContactPeoplePolicy
): Policy9Options | undefined {
  const hasProfile = policy.affinityProfile != null;
  const hasLocalPart = policy.matchLocalPart != null;
  const hasExcludeAutomated = policy.excludeAutomated != null;
  if (!hasProfile && !hasLocalPart && !hasExcludeAutomated) return undefined;
  return {
    ...(hasProfile ? { affinityProfile: policy.affinityProfile } : {}),
    ...(hasLocalPart ? { matchLocalPart: policy.matchLocalPart } : {}),
    ...(hasExcludeAutomated
      ? { excludeAutomated: policy.excludeAutomated }
      : {}),
  };
}

function gatedOption<T>(
  value: T | undefined,
  policyVersion: number | undefined,
  minVersion: number
): T | undefined {
  return value !== undefined &&
    policyVersion !== undefined &&
    policyVersion >= minVersion
    ? value
    : undefined;
}

function recordListOrderTelemetry(
  span: Span,
  sentLists: boolean,
  upgradedLists: boolean,
  answeredPage: boolean
): void {
  let outcome = 'unknown';
  if (sentLists || upgradedLists) outcome = 'sent';
  else if (answeredPage) outcome = 'unsupported';
  span.setAttr('contacts.list_order', outcome);
  span.setAttr('contacts.list_order_resent', upgradedLists);
}

/** Searches with host-policy-gated extensions (`listPriority`/`onlyListed` on
 * policy >= 7, unified people options on policy >= 9). On a host whose policy
 * is not yet known, the first call uses policy-5-compatible fields; if the
 * host answers with a newer policy, the search is sent once more with the
 * requested options so the first window already uses them. */
async function searchWithHostPolicy(
  people: PeopleCache,
  policy: ContactPeoplePolicy,
  search: (
    lists: ListOrder | undefined,
    unified: Policy9Options | undefined
  ) => ReturnType<PeopleCache['search']>,
  span: Span
): ReturnType<PeopleCache['search']> {
  const lists = listOrder(policy);
  const unified = policy9Options(policy);
  const known = knownPeoplePolicy(people);
  const initialLists = gatedOption(lists, known, LIST_ORDER_POLICY_VERSION);
  const initialUnified = gatedOption(
    unified,
    known,
    UNIFIED_PEOPLE_POLICY_VERSION
  );
  const first = await search(initialLists, initialUnified);
  const answered = first.kind === 'page' ? first.policyVersion : undefined;
  const nextLists =
    initialLists ?? gatedOption(lists, answered, LIST_ORDER_POLICY_VERSION);
  const nextUnified =
    initialUnified ??
    gatedOption(unified, answered, UNIFIED_PEOPLE_POLICY_VERSION);
  const upgradedLists = !initialLists && !!nextLists;
  const upgradedUnified = !initialUnified && !!nextUnified;
  const result =
    upgradedLists || upgradedUnified
      ? await search(nextLists, nextUnified)
      : first;
  if (result.kind === 'page') {
    recordPeoplePolicy(people, result.policyVersion);
    span.setAttr('contacts.policy_version', result.policyVersion);
  }
  if (lists) {
    recordListOrderTelemetry(
      span,
      !!initialLists,
      upgradedLists,
      result.kind === 'page'
    );
  }
  return result;
}

/** Reads the local ranked projection. Returns undefined when this tab has no
 * usable cache for the viewer: no host, a retired or unsupported host, an
 * unbound viewer, a pending context, or an older people policy. */
async function readLocalWindow(
  host: ContactDirectoryHost | undefined,
  {
    viewer,
    request,
    policy,
    policyKey,
    limit,
    signal,
    online,
    span,
  }: WindowInput
): Promise<ContactDirectoryPage | undefined> {
  const people = host?.people;
  if (!host || host.disabled || !people) return undefined;

  const generation = await readContactCacheScope(host, viewer, signal);
  if (!generation) return undefined;

  // A continuation only resumes the storage generation that issued it.
  if (
    request.cursor?.source === 'people' &&
    request.cursor.generation !== generation
  )
    throw new ContactDirectoryScopeError();

  const search = (
    lists: ListOrder | undefined,
    unified: Policy9Options | undefined
  ) =>
    people.search({
      mode: policy.mode,
      excluded: policy.excluded,
      senderDomain: null,
      ...lists,
      ...unified,
      scope: { identity: viewer, storageGeneration: generation },
      query: request.query,
      limit,
      nowMs: Date.now(),
      cursor: request.cursor?.after,
    });
  const named = cachedNamedRead(host, { viewer, request, policy, span });
  named.start(knownPeoplePolicy(people));
  let result: Awaited<ReturnType<typeof people.search>>;
  try {
    result = await span.span('contacts.read_cached_window', () =>
      searchWithHostPolicy(people, policy, search, span)
    );
  } catch (error) {
    if (
      isStaleHydrationScopeError(error) ||
      (error instanceof Error &&
        error.message === 'contact search cursor changed')
    )
      throw new ContactDirectoryScopeError();
    throw error;
  }
  signal.throwIfAborted();
  const correspondents = await awaitCachedNamed(
    named.forPage(result),
    signal,
    span
  );
  await assertContactCacheScope(host, viewer, generation, signal);

  // Native hosts (desktop, iOS, Android) keep an older policy until their next
  // app release; its windows stay local, and a Mail first page is ranked here.
  if (
    result.kind !== 'page' ||
    result.policyVersion < PEOPLE_MIN_POLICY_VERSION ||
    result.policyVersion > PEOPLE_POLICY_VERSION
  ) {
    // A local continuation cannot move to the server's ID-ordered pages.
    if (request.cursor) throw new ContactDirectoryScopeError();
    return undefined;
  }
  if (result.people.length > limit)
    throw new Error('Contact response exceeds its window');

  const sync = localSync(viewer, generation, result.people.length);
  const page: ContactDirectoryPage = {
    users: result.people.map((person) => ({
      id: person.userId,
      name: person.name,
      email: person.email,
      lastInteraction:
        person.lastInteractionMs == null
          ? undefined
          : new Date(person.lastInteractionMs),
    })),
    people: result.people,
    query: request.query,
    source: 'cache',
    sync,
    offline: !online,
    nextCursor: result.nextCursor
      ? {
          source: 'people',
          userId: viewer,
          query: request.query,
          generation,
          after: result.nextCursor,
          policyKey,
        }
      : null,
  };
  return correspondents
    ? listCorrespondentsFirst(page, correspondents, { request, policy, span })
    : page;
}

/** A host before people policy 9 ranks a Mail window by name tier and
 * address alone: it reads no sent-mail correspondence and no address local
 * part. So its first page of a typed Mail search is ranked as a server page
 * is, by who the text names and how the viewer corresponds with them; a host
 * on policy 9 ranks by both itself and its page is left as it comes. */
function ranksWithoutCorrespondence(
  policyVersion: number,
  typed: TypedText,
  request: ContactDirectoryRequest,
  policy: ContactPeoplePolicy
): boolean {
  return (
    policy.affinityProfile != null &&
    policyVersion >= PEOPLE_MIN_POLICY_VERSION &&
    policyVersion < UNIFIED_PEOPLE_POLICY_VERSION &&
    !request.cursor &&
    !!typed.text
  );
}

/** The most people an older host's first Mail page reads by key, in two
 * keyed reads: the server path's capped lookup, then the rest of the scored
 * recipients and teammates it leaves out, which the server path finds by name
 * instead. */
const MAX_LOCAL_NAMED_LOOKUP = 2 * MAX_RECORD_SELECTION_PAGE_SIZE;

/** The IDs an older host's first Mail page reads by key, in keyed-read
 * batches: the server path's lookup first, so a cap drops the same people. */
function selectLocalNamedLookupIds(
  typed: TypedText,
  policy: ContactPeoplePolicy,
  emailRecipients: readonly string[] | undefined,
  teammates: readonly string[] | undefined
): string[][] {
  const ids = new Set(
    selectNamedLookupIds(typed, policy, emailRecipients, teammates)
  );
  if (!typed.identity) {
    for (const raw of [...(emailRecipients ?? []), ...(teammates ?? [])]) {
      if (ids.size >= MAX_LOCAL_NAMED_LOOKUP) break;
      const supported = canonicalContactUserId(raw);
      if (supported) ids.add(supported);
    }
  }
  const all = [...ids];
  const batches: string[][] = [];
  for (let at = 0; at < all.length; at += MAX_RECORD_SELECTION_PAGE_SIZE)
    batches.push(all.slice(at, at + MAX_RECORD_SELECTION_PAGE_SIZE));
  return batches;
}

/** What the keyed read of who a typed Mail search names came to. */
type CachedNamed =
  | { state: 'answered'; users: IUser[] }
  | { state: 'failed' }
  | { state: 'late' };

/** The scored recipients and teammates a typed search may name, read from the
 * local cache by key. The window of a host that cannot rank them may list
 * them on a later page or, named only by an address local part, not at all.
 * Never rejects: a failure is an outcome. */
async function readCachedNamedPeople(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  typed: TypedText,
  {
    viewer,
    request,
    policy,
    span,
  }: Pick<WindowInput, 'viewer' | 'request' | 'policy' | 'span'>
): Promise<CachedNamed> {
  const batches = selectLocalNamedLookupIds(
    typed,
    policy,
    request.emailRecipients,
    request.teammates
  );
  if (!batches.length) return { state: 'answered', users: [] };
  return span.span('contacts.read_cached_named', async (read) => {
    read.setAttr('contacts.lookup_count', batches.flat().length);
    read.setAttr('contacts.batch_count', batches.length);
    try {
      const found = await Promise.all(
        batches.map((ids) =>
          readCachedContacts(host, viewer, ids, { priority: 'typed-search' })
        )
      );
      const users = found.flat();
      read.setAttr('contacts.result_count', users.length);
      return { state: 'answered', users };
    } catch (error) {
      read.error(error);
      return { state: 'failed' };
    }
  });
}

/** Starts the keyed read at most once, as soon as a host policy says its page
 * will not rank by correspondence: the policy the host answered before, so
 * the read runs beside the search, or the policy of the search's own answer. */
function cachedNamedRead(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  input: Pick<WindowInput, 'viewer' | 'request' | 'policy' | 'span'>
) {
  const typed = typedText(input.request.query);
  let read: Promise<CachedNamed> | undefined;
  const ranks = (policyVersion: number | undefined) =>
    policyVersion !== undefined &&
    ranksWithoutCorrespondence(
      policyVersion,
      typed,
      input.request,
      input.policy
    );
  return {
    start(policyVersion: number | undefined): void {
      if (ranks(policyVersion))
        read ??= readCachedNamedPeople(host, typed, input);
    },
    /** For the page the host answered, the read, or undefined when its policy
     * ranks by correspondence itself. */
    forPage(
      result: Awaited<ReturnType<PeopleCache['search']>>
    ): Promise<CachedNamed> | undefined {
      if (result.kind !== 'page' || !ranks(result.policyVersion))
        return undefined;
      read ??= readCachedNamedPeople(host, typed, input);
      return read;
    },
  };
}

/** The people the keyed read found, waiting at most `NAMED_READ_BUDGET_MS`
 * once the host's own page is in, as a server page waits for its reads. A
 * read that fails or is late costs the page those people only: its own rows
 * are still ranked. */
async function awaitCachedNamed(
  read: Promise<CachedNamed> | undefined,
  signal: AbortSignal,
  span: Span
): Promise<IUser[] | undefined> {
  if (!read) return undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<CachedNamed>((resolve) => {
    timer = setTimeout(() => resolve({ state: 'late' }), NAMED_READ_BUDGET_MS);
  });
  const outcome = await Promise.race([read, late]);
  clearTimeout(timer);
  signal.throwIfAborted();
  span.setAttr('contacts.cached_named_read', outcome.state);
  return outcome.state === 'answered' ? outcome.users : [];
}

/** Lists the people a typed search names first on an older host's page,
 * with `named` set so the list ranks them as it ranks a server page. */
function listCorrespondentsFirst(
  page: ContactDirectoryPage,
  correspondents: IUser[],
  { request, policy, span }: Pick<WindowInput, 'request' | 'policy' | 'span'>
): ContactDirectoryPage {
  const excluded = new Set(policy.excluded.map((id) => id.toLowerCase()));
  const { users, named } = listNamedFirst(typedText(request.query), policy, {
    exact: [],
    named: [],
    lookedUp: correspondents.filter(
      (user) => !excluded.has(user.id.toLowerCase())
    ),
    page: page.users,
  });
  span.setAttr('contacts.named_exact_count', named.exact.length);
  span.setAttr('contacts.named_word_start_count', named.wordStart.length);
  return { ...page, users, named };
}

/** A server page that remembers, on itself and on its continuation, that it
 * stands in for a late cache: every page of such a window keeps its place. */
async function readLateAwareServerWindow(
  input: WindowInput,
  cacheLate: boolean
): Promise<ContactDirectoryPage> {
  const page = await readServerWindow(input);
  const cursor = input.request.cursor;
  const localLate =
    cacheLate || (cursor?.source === 'server' && cursor.localLate === true);
  if (!localLate) return page;
  return {
    ...page,
    localLate,
    nextCursor:
      page.nextCursor?.source === 'server'
        ? { ...page.nextCursor, localLate }
        : page.nextCursor,
  };
}

/** The most people one lookup by ID reads: the server's bound for a request. */
const MAX_NAMED_LOOKUP = 500;

/** How long a first server page waits, once its own rows have landed, for the
 * reads of who its text names. */
const NAMED_READ_BUDGET_MS = 2_000;

/** What one extra read came to: its answer, a failure, or nothing in time. */
type ExtraRead<Answer> =
  | { state: 'answered'; answer: Answer | undefined }
  | { state: 'failed' }
  | { state: 'late' };

/** Settles with the read, or as late once `deadline` passes. */
async function extraRead<Answer>(
  read: Promise<Answer> | undefined,
  deadline: Promise<'late'>
): Promise<ExtraRead<Answer>> {
  if (!read) return { state: 'answered', answer: undefined };
  const settle = async (): Promise<ExtraRead<Answer>> => {
    try {
      return { state: 'answered', answer: await read };
    } catch {
      return { state: 'failed' };
    }
  };
  const first = await Promise.race([settle(), deadline]);
  return first === 'late' ? { state: 'late' } : first;
}

/** The rows one extra read answered with, or none when it failed, was late or
 * answered past its bound. */
function answeredRows<Answer>(
  read: ExtraRead<Answer>,
  rows: (answer: Answer) => readonly ContactDirectoryFieldsFragment[],
  bound: number
): readonly ContactDirectoryFieldsFragment[] | undefined {
  if (read.state !== 'answered') return undefined;
  const found = read.answer ? rows(read.answer) : [];
  return found.length > bound ? undefined : found;
}

/** The people the server finds by the typed text's names. With
 * `enable-named-contact-search` it reads the whole directory, ranked by list
 * group and then exact names, and the local ranking's rules classify each
 * person. Without it, it reads the exact name matches of a scan of the first
 * 2,000 contacts, listed as exact. */
async function readServerNames({
  request,
  limit,
  signal,
  span,
}: WindowInput): Promise<{
  viewer: string;
  rows: readonly ContactDirectoryFieldsFragment[];
  exact: boolean;
}> {
  const wholeDirectory = isFeatureEnabled(enableNamedContactSearch);
  span.setAttr(
    'contacts.named_read',
    wholeDirectory ? 'whole_directory' : 'exact_scan'
  );
  if (wholeDirectory) {
    const answer = await span.span('contacts.read_server_named_by', () =>
      fetchContactNamedPeople({ search: request.query, limit }, signal)
    );
    return {
      viewer: answer.user.id,
      rows: answer.user.contactsNamedBy,
      exact: false,
    };
  }
  const answer = await span.span('contacts.read_server_exact', () =>
    fetchContactReferencePage(
      { limit, search: request.query, matching: 'ANY_NAME' },
      signal
    )
  );
  return {
    viewer: answer.user.id,
    rows: answer.user.contacts.nodes,
    exact: true,
  };
}

/** Reads the people typed text may name, for the first server page: the
 * server's people named by the text (`readServerNames`), and by ID a whole
 * typed address or the viewer's teammates (the first 500); a lookup by ID
 * finds a person however large the directory is. Each read only adds people
 * to rank, so one that fails, or has not answered when the page's own rows
 * are in and the budget is spent, costs the page those people and nothing
 * else: the other read's people and the page's own rows are still ranked. */
async function readNamedPeople(
  typed: TypedText,
  input: WindowInput,
  page: Promise<unknown>
): Promise<{
  exact: readonly ContactDirectoryFieldsFragment[];
  named: readonly ContactDirectoryFieldsFragment[];
  lookedUp: readonly ContactDirectoryFieldsFragment[];
}> {
  const { viewer, request, limit, signal, span } = input;
  if (!typed.text) return { exact: [], named: [], lookedUp: [] };

  // A whole address names one person; any other text may name a frequent email
  // recipient (when an affinityProfile is set) or a teammate without letting one
  // list starve the other out of the 500-ID lookup cap.
  const lookupIds = selectNamedLookupIds(
    typed,
    input.policy,
    request.emailRecipients,
    request.teammates
  );
  let timer: ReturnType<typeof setTimeout> | undefined;
  const budget = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, NAMED_READ_BUDGET_MS);
  });
  const deadline = (async (): Promise<'late'> => {
    await Promise.allSettled([page, budget]);
    return 'late';
  })();
  const [names, lookedUp] = await Promise.all([
    extraRead(
      // No name is an address: a whole one is looked up by ID, and nothing
      // names part of one.
      typed.text.includes('@') ? undefined : readServerNames(input),
      deadline
    ),
    extraRead(
      lookupIds.length
        ? span.span('contacts.read_server_named', () =>
            fetchContactDirectoryByIds(lookupIds, signal)
          )
        : undefined,
      deadline
    ),
  ]);
  clearTimeout(timer);
  // A superseded read ends here, whatever its reads answered.
  signal.throwIfAborted();
  const answeredViewers = [
    names.state === 'answered' ? names.answer?.viewer : undefined,
    lookedUp.state === 'answered' ? lookedUp.answer?.user.id : undefined,
  ];
  if (answeredViewers.some((id) => id !== undefined && id !== viewer))
    throw new ContactDirectoryScopeError();

  const found = {
    names: answeredRows(names, (answer) => answer.rows, limit),
    lookedUp: answeredRows(
      lookedUp,
      (answer) => answer.user.contactsByUserIds,
      lookupIds.length
    ),
  };
  if ([names, lookedUp].some((read) => read.state === 'late'))
    span.setAttr('contacts.named_late', true);
  if (!found.names || !found.lookedUp)
    span.setAttr('contacts.named_failed', true);
  const exact = names.state === 'answered' && names.answer?.exact === true;
  return {
    exact: exact ? (found.names ?? []) : [],
    named: exact ? [] : (found.names ?? []),
    lookedUp: found.lookedUp ?? [],
  };
}

/** Lists the people the text names ahead of the rest of the server's page,
 * each person once: the server's exact matches, then everyone read whom the
 * text names exactly, then those it names by a word start, then the page.
 * `named` people come in the server's rank order, ahead of the other reads. */
function listNamedFirst(
  typed: TypedText,
  policy: ContactPeoplePolicy,
  people: { exact: IUser[]; named: IUser[]; lookedUp: IUser[]; page: IUser[] }
): { users: IUser[]; named: NonNullable<ContactDirectoryPage['named']> } {
  const listed = new Map<string, IUser>();
  const add = (users: IUser[]) => {
    const added: string[] = [];
    for (const user of users) {
      if (listed.has(user.id)) continue;
      listed.set(user.id, user);
      added.push(user.id);
    }
    return added;
  };
  const matchLocalPart = policy.matchLocalPart === true;
  const read = [...people.named, ...people.lookedUp, ...people.page];
  const exactLocalPart = matchLocalPart
    ? add(
        [...people.exact, ...read].filter(
          (user) => namedBy(typed, user, matchLocalPart) === 'exactLocalPart'
        )
      )
    : [];
  const named: NonNullable<ContactDirectoryPage['named']> = {
    ...(exactLocalPart.length ? { exactLocalPart } : {}),
    exact: add([
      ...people.exact,
      ...read.filter(
        (user) => namedBy(typed, user, matchLocalPart) === 'exact'
      ),
    ]),
    wordStart: add(read.filter((user) => namedBy(typed, user, matchLocalPart))),
  };
  const contains =
    policy.affinityProfile != null || matchLocalPart
      ? add(read.filter((user) => containsNameTerms(typed, user)))
      : [];
  if (contains.length) named.contains = contains;
  add(people.page);
  return { users: [...listed.values()], named };
}

/** Without a usable local cache, reads one bounded server page. The server
 * filters by name/email subsequence in contact-ID order, without the local
 * ranking, so a person typed by name can be far down the page or past it. The
 * first page of a typed search therefore also reads the people the text names
 * and lists them first. Explicit exclusions are applied here. A page may be
 * empty and still continue. */
async function readServerWindow(
  input: WindowInput
): Promise<ContactDirectoryPage> {
  const { viewer, request, policy, policyKey, limit, signal, online, span } =
    input;
  // A server continuation cannot resume a local page.
  if (request.cursor && request.cursor.source !== 'server')
    throw new ContactDirectoryScopeError();

  const typed = typedText(request.cursor ? '' : request.query);
  const pageRead = span.span('contacts.read_server_window', () =>
    fetchContactDirectoryPage(
      {
        limit,
        after: request.cursor?.after ?? null,
        search: request.query || null,
      },
      signal
    )
  );
  const [result, namedPeople] = await Promise.all([
    pageRead,
    readNamedPeople(typed, input, pageRead),
  ]);
  if (result.user.id !== viewer) throw new ContactDirectoryScopeError();

  const page = result.user.contacts;
  if (page.nodes.length > limit)
    throw new Error('Contact response exceeds its window');

  const excluded = new Set(policy.excluded.map((id) => id.toLowerCase()));
  const eligible = (contacts: readonly ContactDirectoryFieldsFragment[]) =>
    contacts
      .map(contactToUser)
      .filter((user) => !excluded.has(user.id.toLowerCase()));
  const { users, named } = listNamedFirst(typed, policy, {
    exact: eligible(namedPeople.exact),
    named: eligible(namedPeople.named),
    lookedUp: eligible(namedPeople.lookedUp),
    page: eligible(page.nodes),
  });

  if (typed.text) {
    span.setAttr('contacts.named_exact_count', named.exact.length);
    span.setAttr('contacts.named_word_start_count', named.wordStart.length);
  }
  return {
    users,
    ...(typed.text ? { named } : {}),
    query: request.query,
    source: 'server',
    sync: 'unavailable',
    offline: !online,
    nextCursor: page.nextCursor
      ? {
          source: 'server',
          userId: viewer,
          query: request.query,
          after: page.nextCursor,
          policyKey,
        }
      : null,
  };
}

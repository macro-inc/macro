import type { IUser } from '@core/user/types';
import type { DateValue } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import { hashKey } from '@tanstack/solid-query';
import { toDate } from 'date-fns';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import {
  type ContactDirectoryPage,
  type RankedPerson,
  readContactDirectory,
} from './directory';
import { createContactDirectoryWindow } from './directory-query';
import { createContactSearchTrace } from './search-trace';

/** Listed pages stay bounded however far a picker or menu is scrolled. */
export const MAX_LISTED_CONTACTS = 500;
const NO_DIRECT_MESSAGES: ReadonlyMap<string, DateValue> = new Map();
const NO_EMAIL_SCORES: ReadonlyMap<string, number> = new Map();
const NO_TEAMMATES: ReadonlySet<string> = new Set();

type WindowParameters = Parameters<typeof createContactDirectoryWindow>;

/** A row below the first page, with the cache generation it was read in. */
type LaterRow = { user: IUser; readIn: number };

/** The rows read for one input, and the cache generations they were read in. */
type ListedPages = {
  key: string;
  first: IUser[];
  firstReadIn: number;
  later: LaterRow[];
  /** Who the first page's text names, when the server or an older native
   * host answered it unranked. */
  named: ContactDirectoryPage['named'];
};

/** A re-read of the first page keeps the pages already listed below it, each
 * row with the generation it was read in. */
function rereadFirstPage(
  listed: ListedPages,
  page: ContactDirectoryPage,
  fresh: IUser[],
  generation: number
): ListedPages {
  const first = new Set(fresh.map((user) => user.id));
  return {
    key: listed.key,
    first: fresh,
    firstReadIn: generation,
    later: listed.later.filter((row) => !first.has(row.user.id)),
    named: page.named,
  };
}

/** The people the viewer works with, known without the local cache. */
type WorkingRelationships = {
  /** Latest direct-message activity per person the viewer has a DM with. */
  directMessages: ReadonlyMap<string, DateValue>;
  /** Sent-mail correspondence scores, for unified `affinityProfile` pages
   * ranked here: server fallback and older native hosts. */
  emailScores: ReadonlyMap<string, number>;
  teammates: ReadonlySet<string>;
  affinityProfile: 'general' | 'email' | 'command' | undefined;
  query: string;
};

const PEOPLE_HALF_LIFE_MS = 30 * 24 * 60 * 60 * 1000;

function combineEffectiveTimestamps(a: number, b: number): number {
  if (a <= 0) return Math.max(b, 0);
  if (b <= 0) return Math.max(a, 0);
  const high = Math.max(a, b);
  const low = Math.min(a, b);
  const diff = high - low;
  if (diff >= 53 * PEOPLE_HALF_LIFE_MS) return high;
  const bonus = Math.round(
    PEOPLE_HALF_LIFE_MS * Math.log2(1 + 2 ** (-diff / PEOPLE_HALF_LIFE_MS))
  );
  return high + bonus;
}

/** Log-sum-exp blended effective timestamp matching `cache-core`'s 30-day
 * half-life scale: 4x email weight (`+2H`) in `email`, 2x Macro weight (`+H`)
 * in `general` and `command`. */
export function blendedPeopleFrecencyMs(
  profile: 'general' | 'email' | 'command',
  macroMs: number,
  emailMs: number
): number {
  const m = macroMs > 0 ? macroMs : 0;
  const e = emailMs > 0 ? emailMs : 0;
  if (m === 0 && e === 0) return 0;
  if (profile === 'email') {
    return combineEffectiveTimestamps(
      e > 0 ? e + 2 * PEOPLE_HALF_LIFE_MS : 0,
      m
    );
  }
  return combineEffectiveTimestamps(m > 0 ? m + PEOPLE_HALF_LIFE_MS : 0, e);
}

/**
 * Orders the first server page, or the first Mail page of a native host on a
 * people policy before 9, as the local ranking orders the same people.
 * When `affinityProfile` is set: exact full-address identity matches lead,
 * followed by strong matches across relationship bands — active collaborators
 * (`blended > 0`) by pure blended frecency, quiet teammates (guaranteed above
 * strangers), then strangers ordered by exact local part > exact name > prefix —
 * followed by name-contains (ordered by band then frecency) and address-only.
 * Unmoved modes without `affinityProfile` preserve the existing DM > teammates
 * > everyone else split with exact before word-start.
 */
function orderServerPage(
  users: IUser[],
  named: NonNullable<ContactDirectoryPage['named']>,
  working: WorkingRelationships
): IUser[] {
  const exactLocalPart = new Set(named.exactLocalPart ?? []);
  const exact = new Set(named.exact);
  const wordStart = new Set(named.wordStart);
  const contains = new Set(named.contains ?? []);
  const normalizedQuery = working.query
    .trim()
    .replace(/^macro\|/i, '')
    .toLowerCase();
  const fullAddressIdentity = normalizedQuery.includes('@')
    ? normalizedQuery
    : undefined;
  const rows = users.map((user, index) => {
    const messaged = toDate(working.directMessages.get(user.id) ?? 0);
    // A missing or unreadable time counts as no direct message.
    const lastMessage = Math.max(messaged.getTime() || 0, 0);
    const isTeammate = working.teammates.has(user.id.toLowerCase());

    let rawMatch = 4;
    if (exactLocalPart.has(user.id)) rawMatch = 0;
    else if (exact.has(user.id)) rawMatch = 1;
    else if (wordStart.has(user.id)) rawMatch = 2;
    else if (contains.has(user.id)) rawMatch = 3;

    // Preserve local `cache-core` stage precedence: full-address identity (-1) >
    // strong matches (0) > name-contains (1) > address-only (2).
    const isIdentity =
      fullAddressIdentity !== undefined &&
      user.email.toLowerCase() === fullAddressIdentity;
    let stageGroup = 2;
    if (isIdentity) stageGroup = -1;
    else if (rawMatch <= 2) stageGroup = 0;
    else if (rawMatch === 3) stageGroup = 1;

    if (working.affinityProfile) {
      const emailFrecency = working.emailScores.get(user.id.toLowerCase()) ?? 0;
      const blended = blendedPeopleFrecencyMs(
        working.affinityProfile,
        lastMessage,
        emailFrecency
      );
      // Band 2 active (`blended > 0`) -> 0; Band 2 quiet teammate floor -> 1;
      // Band 0 strangers -> 2. Across all strong tiers, band always beats tier.
      let closeness = 2;
      if (blended > 0) closeness = 0;
      else if (isTeammate) closeness = 1;
      return {
        user,
        index,
        stageGroup,
        closeness,
        // Active Band 2 strong matches collapse into one frecency-ordered tier.
        match: stageGroup === 0 && closeness === 0 ? 0 : rawMatch,
        rawMatch,
        score: blended,
      };
    }

    let closeness = 2;
    if (lastMessage > 0) closeness = 0;
    else if (isTeammate) closeness = 1;

    return {
      user,
      index,
      stageGroup,
      closeness,
      match: rawMatch,
      rawMatch,
      score: lastMessage,
    };
  });
  return rows
    .sort(
      (a, b) =>
        a.stageGroup - b.stageGroup ||
        a.closeness - b.closeness ||
        a.match - b.match ||
        b.score - a.score ||
        a.rawMatch - b.rawMatch ||
        a.index - b.index
    )
    .map((row) => row.user);
}

/**
 * A directory window whose further pages are listed below the earlier ones, up
 * to a bound. Takes the window's arguments and returns its shape, with `data`
 * holding every listed row and the current continuation. Only `eligible` rows
 * are listed, so rows a caller drops never count toward the bound. Each
 * search's paging is traced as one `contacts.search` span.
 */
export function createContactDirectoryList(
  scope: WindowParameters[0],
  reader?: WindowParameters[1],
  enabled: Accessor<boolean> = () => true,
  options: NonNullable<WindowParameters[3]> & {
    eligible?: (user: IUser) => boolean;
    /** Latest direct-message activity per person, to order unranked first
     * pages (server, or an older native host's Mail page). */
    directMessages?: Accessor<ReadonlyMap<string, DateValue>>;
    /** Sent-mail correspondence scores, to order unranked `emailRecipient`
     * first pages (server, or an older native host's). */
    emailScores?: Accessor<ReadonlyMap<string, number>>;
  } = {}
) {
  const eligible = (users: IUser[]) =>
    options.eligible ? users.filter(options.eligible) : users;
  const trace = createContactSearchTrace(
    reader ?? readContactDirectory,
    MAX_LISTED_CONTACTS,
    eligible,
    () => options.resetKey?.()
  );
  createEffect(
    on(enabled, (active) => {
      if (!active) trace.close();
    })
  );
  onCleanup(trace.close);
  const window = createContactDirectoryWindow(
    scope,
    trace.read,
    enabled,
    options
  );
  /** What the listed pages belong to: the account, the text, and who is eligible. */
  const listKey = () => {
    const current = scope();
    return hashKey([
      current.userId,
      current.host?.clientId,
      window.search(),
      options.policy?.(),
      options.resetKey?.(),
    ]);
  };
  let listed: ListedPages | undefined;
  // The server does not rank its pages, nor does an older native host rank a
  // Mail page by correspondence. Only the first is ordered here: later pages
  // are listed below it, and never move rows already shown.
  const firstPage = (pages: ListedPages) =>
    pages.named
      ? orderServerPage(pages.first, pages.named, {
          directMessages: options.directMessages?.() ?? NO_DIRECT_MESSAGES,
          emailScores: options.emailScores?.() ?? NO_EMAIL_SCORES,
          teammates: options.teammates?.() ?? NO_TEAMMATES,
          affinityProfile: options.policy?.().affinityProfile ?? undefined,
          query: window.search(),
        })
      : pages.first;
  const data = createMemo<ContactDirectoryPage | undefined>((shown) => {
    const page = window.data();
    const key = listKey();
    if (!page) {
      // The window drops its page while it reads the next one, re-reads the
      // first after a contact change, or fails. Keep the rows already listed
      // for this input; closing or a new input starts again at page one. The
      // kept rows offer no continuation: the window has no page to advance
      // from, so a request for the next one would do nothing. Returning to an
      // earlier input later starts again at page one.
      if (!enabled() || listed?.key !== key) listed = undefined;
      const kept = !!listed && (window.loading() || !!window.error());
      if (!kept || !shown) return undefined;
      return shown.nextCursor ? { ...shown, nextCursor: null } : shown;
    }

    const fresh = eligible(page.users);
    const generation = window.generation();
    if (listed?.key !== key) {
      listed = {
        key,
        first: fresh,
        firstReadIn: generation,
        later: [],
        named: page.named,
      };
    } else if (window.continued()) {
      const known = new Set([
        ...listed.first.map((user) => user.id),
        ...listed.later.map((row) => row.user.id),
      ]);
      const room = MAX_LISTED_CONTACTS - listed.first.length;
      listed = {
        ...listed,
        later: [
          ...listed.later,
          ...fresh
            .filter((user) => !known.has(user.id))
            .map((user) => ({ user, readIn: generation })),
        ].slice(0, Math.max(room, 0)),
      };
    } else {
      listed = rereadFirstPage(listed, page, fresh, generation);
    }

    // An unranked first page (server, or an older native host's Mail page)
    // also lists the people its text names, however many, so the bound
    // applies to what is listed, not to each page.
    const users = [
      ...firstPage(listed),
      ...listed.later.map((row) => row.user),
    ].slice(0, MAX_LISTED_CONTACTS);
    // Ranking metadata accompanies only the listed rows, newest page first.
    const ids = new Set(users.map((user) => user.id));
    const people = new Map<string, RankedPerson>();
    for (const person of [...(page.people ?? []), ...(shown?.people ?? [])]) {
      if (ids.has(person.userId) && !people.has(person.userId))
        people.set(person.userId, person);
    }
    return {
      ...page,
      users,
      // Whether the first listed page was ranked, whichever page landed last.
      named: listed.named,
      people: [...people.values()],
      nextCursor: users.length < MAX_LISTED_CONTACTS ? page.nextCursor : null,
    };
  });

  const [loadingMore, setLoadingMore] = createSignal(false);
  /** One page in flight at a time; the bound and the last page end the list. */
  const loadNext = async () => {
    if (loadingMore() || !data()?.nextCursor) return;
    setLoadingMore(true);
    try {
      await window.loadNext();
    } finally {
      setLoadingMore(false);
    }
  };

  return {
    ...window,
    data,
    /** Names the growing list on screen; appending a page keeps it. */
    windowKey: () => (data() ? listKey() : undefined),
    /** Whether every row listed that `shown` keeps was read in the current
     * generation. Read after `data`, which it describes. */
    readNow: (shown: (user: IUser) => boolean = () => true) => {
      if (!listed) return false;
      const generation = window.generation();
      // Rows below a first page that fills the bound are kept but not listed.
      const room = Math.max(MAX_LISTED_CONTACTS - listed.first.length, 0);
      return (
        listed.firstReadIn === generation &&
        listed.later
          .slice(0, room)
          .every((row) => row.readIn === generation || !shown(row.user))
      );
    },
    loadingMore,
    loadNext,
    next: () => fireAndForget(loadNext(), 'contacts'),
  };
}

export type ContactDirectoryList = ReturnType<
  typeof createContactDirectoryList
>;

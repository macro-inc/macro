import type { MachineDef } from '@macro-inc/machine';
import type { ListFindHit, ListFindSnapshot } from './list-find-matches';

/**
 * A list find's reads of the list's own query, as a state machine.
 *
 * Pure: no Solid, timers or queries. The controller's scopes run the reads.
 *
 * Lifecycle: closed → idle (open, nothing typed) → reading (first page) →
 * ready ⇄ paging (one later page, asked for by a step) | failed.
 *
 * Reads are for one term over one list query (`listKey`: the list's filters,
 * sort and grouping). Typing another term, or the list changing its query
 * while the bar is open, starts over and abandons the read in flight; the
 * same term over the same query leaves it alone. At most one page is in
 * flight, and only `more` (a step near the end of the matches) asks for one
 * after the first.
 */
export type FindReadState =
  | { readonly t: 'closed' }
  | { readonly t: 'idle' }
  | {
      readonly t: 'reading';
      readonly term: string;
      readonly listKey: string;
    }
  | {
      readonly t: 'ready';
      readonly term: string;
      readonly listKey: string;
      /** Undefined when the list can't be read beyond its loaded rows. */
      readonly snapshot: ListFindSnapshot | undefined;
    }
  | {
      readonly t: 'paging';
      readonly term: string;
      readonly listKey: string;
      readonly snapshot: ListFindSnapshot;
    }
  | { readonly t: 'failed'; readonly term: string; readonly listKey: string };

export type FindReadEvent =
  | { readonly t: 'open' }
  | { readonly t: 'close' }
  /** The term (lower-cased, undefined for none) or the list query changed. */
  | {
      readonly t: 'query';
      readonly term: string | undefined;
      readonly listKey: string;
    }
  /** A page landed (the first, or one `more` asked for). */
  | {
      readonly t: 'read';
      readonly term: string;
      readonly listKey: string;
      readonly snapshot: ListFindSnapshot | undefined;
    }
  | {
      readonly t: 'read-failed';
      readonly term: string;
      readonly listKey: string;
    }
  /** A step came near the end of the known matches: read the next page. */
  | { readonly t: 'more' };

const sameRead = (
  state: { term: string; listKey: string },
  event: { term: string; listKey: string }
) => state.term === event.term && state.listKey === event.listKey;

const onQuery = (
  state: FindReadState,
  event: FindReadEvent
): { state: FindReadState } | undefined => {
  if (event.t !== 'query') return undefined;
  if (event.term === undefined) {
    return state.t === 'idle' ? undefined : { state: { t: 'idle' } };
  }
  if (
    (state.t === 'reading' ||
      state.t === 'ready' ||
      state.t === 'paging' ||
      state.t === 'failed') &&
    sameRead(state, { term: event.term, listKey: event.listKey })
  ) {
    return undefined;
  }
  return {
    state: { t: 'reading', term: event.term, listKey: event.listKey },
  };
};

const onClose = (event: FindReadEvent) =>
  event.t === 'close' ? { state: { t: 'closed' } as const } : undefined;

export const FIND_READ_MACHINE: MachineDef<FindReadState, FindReadEvent> = {
  closed: {
    on: (_state, event) =>
      event.t === 'open' ? { state: { t: 'idle' } } : undefined,
  },
  idle: {
    on: (state, event) => onClose(event) ?? onQuery(state, event),
  },
  reading: {
    on: (state, event) => {
      if (event.t === 'read' && sameRead(state, event)) {
        return {
          state: {
            t: 'ready',
            term: state.term,
            listKey: state.listKey,
            snapshot: event.snapshot,
          },
        };
      }
      if (event.t === 'read-failed' && sameRead(state, event)) {
        return {
          state: { t: 'failed', term: state.term, listKey: state.listKey },
        };
      }
      return onClose(event) ?? onQuery(state, event);
    },
  },
  ready: {
    on: (state, event) => {
      if (event.t === 'more') {
        if (!state.snapshot?.hasMore) return undefined;
        return {
          state: {
            t: 'paging',
            term: state.term,
            listKey: state.listKey,
            snapshot: state.snapshot,
          },
        };
      }
      return onClose(event) ?? onQuery(state, event);
    },
  },
  paging: {
    on: (state, event) => {
      if (event.t === 'read' && sameRead(state, event)) {
        return {
          state: {
            t: 'ready',
            term: state.term,
            listKey: state.listKey,
            snapshot: event.snapshot ?? state.snapshot,
          },
        };
      }
      // A later page that fails keeps the matches read so far and stops
      // asking for more.
      if (event.t === 'read-failed' && sameRead(state, event)) {
        return {
          state: {
            t: 'ready',
            term: state.term,
            listKey: state.listKey,
            snapshot: { ...state.snapshot, hasMore: false },
          },
        };
      }
      return onClose(event) ?? onQuery(state, event);
    },
  },
  failed: {
    on: (state, event) => onClose(event) ?? onQuery(state, event),
  },
};

/**
 * A jump to a match, as a state machine: reveal it when its row is loaded, or
 * load the list's next page and look again, a bounded number of times. A
 * find over the loaded rows only (no full read) extends past its last match
 * the same way: it loads pages until a new match shows, or the list ends.
 */
export type FindJumpState =
  | { readonly t: 'idle' }
  | {
      readonly t: 'seeking';
      readonly hit: ListFindHit;
      /** Pages loaded for this jump so far. */
      readonly pages: number;
      /**
       * The step came hard on the one before (a held key): load the list
       * toward it only if stepping pauses here.
       */
      readonly settle: boolean;
    }
  | {
      readonly t: 'extending';
      /** How many matches there were when Enter passed the last one. */
      readonly from: number;
      readonly pages: number;
    };

export type FindJumpEvent =
  | { readonly t: 'jump'; readonly hit: ListFindHit; readonly settle: boolean }
  /** Enter passed the last loaded match: look in the pages below. */
  | { readonly t: 'extend'; readonly from: number }
  /** A page loaded; look for the row again. */
  | { readonly t: 'paged' }
  /** The row was revealed, or can't be reached. */
  | { readonly t: 'done' }
  | { readonly t: 'cancel' };

/** Pages one jump may load before it gives up on a match. */
export const MAX_JUMP_PAGES = 40;

const onJumpOrExtend = (
  event: FindJumpEvent
): { state: FindJumpState } | undefined => {
  if (event.t === 'jump') {
    return {
      state: { t: 'seeking', hit: event.hit, pages: 0, settle: event.settle },
    };
  }
  if (event.t === 'extend') {
    return {
      state: { t: 'extending', from: event.from, pages: 0 },
    };
  }
  return undefined;
};

/** The next page of a jump, or the end of it at the page cap. */
const nextPage = <S extends { pages: number }>(state: S) => {
  const pages = state.pages + 1;
  return pages >= MAX_JUMP_PAGES ? undefined : { ...state, pages };
};

export const FIND_JUMP_MACHINE: MachineDef<FindJumpState, FindJumpEvent> = {
  idle: { on: (_state, event) => onJumpOrExtend(event) },
  seeking: {
    on: (state, event) => {
      if (event.t === 'paged') {
        const next = nextPage(state);
        return { state: next ?? { t: 'idle' } };
      }
      return onJumpOrExtend(event) ?? { state: { t: 'idle' } };
    },
  },
  extending: {
    on: (state, event) => {
      // At most one step waits for the next page: more steps while it loads
      // (a held Enter's repeats) are dropped, so its arrival moves one match.
      if (event.t === 'extend' && event.from === state.from) return undefined;
      if (event.t === 'paged') {
        const next = nextPage(state);
        return { state: next ?? { t: 'idle' } };
      }
      return onJumpOrExtend(event) ?? { state: { t: 'idle' } };
    },
  },
};

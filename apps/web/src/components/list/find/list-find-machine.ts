import type { MachineDef } from '@macro-inc/machine';
import type { ListFindHit, ListFindHydration } from './list-find-matches';

/**
 * A list find's background read, as a state machine.
 *
 * Pure: no Solid, timers or queries. The controller's scopes run the read.
 *
 * Lifecycle: closed → idle (open, nothing typed) → reading → ready | failed.
 *
 * A read is for one term over one list query (`listKey`: the list's filters,
 * sort and grouping). Typing another term, or the list changing its query
 * while the bar is open, starts a new read and abandons the old one; the same
 * term over the same query leaves a running or finished read alone.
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
      /** Undefined when the list has no background read. */
      readonly result: ListFindHydration | undefined;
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
  | {
      readonly t: 'read';
      readonly term: string;
      readonly listKey: string;
      readonly result: ListFindHydration | undefined;
    }
  | {
      readonly t: 'read-failed';
      readonly term: string;
      readonly listKey: string;
    };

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
    (state.t === 'reading' || state.t === 'ready' || state.t === 'failed') &&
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
            result: event.result,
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
    on: (state, event) => onClose(event) ?? onQuery(state, event),
  },
  failed: {
    on: (state, event) => onClose(event) ?? onQuery(state, event),
  },
};

/**
 * A jump to a match, as a state machine: reveal it when its row is loaded, or
 * load the list's next page and look again, a bounded number of times.
 */
export type FindJumpState =
  | { readonly t: 'idle' }
  | {
      readonly t: 'seeking';
      readonly hit: ListFindHit;
      /** Pages loaded for this jump so far. */
      readonly pages: number;
    };

export type FindJumpEvent =
  | { readonly t: 'jump'; readonly hit: ListFindHit }
  /** A page loaded; look for the row again. */
  | { readonly t: 'paged' }
  /** The row was revealed, or can't be reached. */
  | { readonly t: 'done' }
  | { readonly t: 'cancel' };

/** Pages one jump may load before it gives up on a match. */
export const MAX_JUMP_PAGES = 40;

export const FIND_JUMP_MACHINE: MachineDef<FindJumpState, FindJumpEvent> = {
  idle: {
    on: (_state, event) =>
      event.t === 'jump'
        ? { state: { t: 'seeking', hit: event.hit, pages: 0 } }
        : undefined,
  },
  seeking: {
    on: (state, event) => {
      if (event.t === 'jump') {
        return { state: { t: 'seeking', hit: event.hit, pages: 0 } };
      }
      if (event.t === 'paged') {
        const pages = state.pages + 1;
        return pages >= MAX_JUMP_PAGES
          ? { state: { t: 'idle' } }
          : { state: { t: 'seeking', hit: state.hit, pages } };
      }
      return { state: { t: 'idle' } };
    },
  },
};

import { createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  DraftPersistFailureCode,
  DraftSaveResult,
} from '../context/compose-capabilities';

/**
 * What the composer knows about its draft's server row.
 *
 * `handle`: ids the composer minted; `queued` records whether a save under
 * them was durably queued. The server may not know them yet. `server`: ids a
 * committed save (or a fetched draft) confirmed, so REST-only actions — send,
 * schedule, attachment uploads — can resolve them.
 */
export type DraftIdentity =
  | { kind: 'none' }
  | {
      kind: 'handle';
      draftId: string;
      threadId?: string;
      inboxId?: string;
      queued: boolean;
    }
  | {
      kind: 'server';
      draftId: string;
      threadId?: string;
      inboxId?: string;
      queued: boolean;
    };

/**
 * Whether edits may autosave. A deterministic server rejection latches the
 * policy: the content stays in the editor, but the same save must never be
 * replayed on its own — a doomed save retried forever would block every
 * queued mutation in the app behind it.
 */
export type DraftSavePolicy =
  | { kind: 'autosaving' }
  | { kind: 'latched'; code: DraftPersistFailureCode };

export type DraftSessionState = {
  identity: DraftIdentity;
  policy: DraftSavePolicy;
  /**
   * Bumped whenever the composer drops its draft (send, discard, emptied,
   * already sent elsewhere). A continuation that captured an older epoch
   * belongs to a draft the user already left behind and must not adopt ids,
   * upload, refetch, or latch — see `isStale`.
   */
  epoch: number;
};

export type DraftSessionEvent =
  /** Mounted on (or restored to) a draft the server already holds. */
  | {
      type: 'seeded';
      draftId?: string | null;
      threadId?: string | null;
      persistence?: 'committed' | 'queued';
      inboxId?: string;
    }
  /** Client handles minted before the first dispatch of a new draft. */
  | { type: 'minted'; draftId: string; threadId?: string }
  /** A save resolved; `epoch` is the value captured before dispatch. */
  | {
      type: 'saved';
      epoch: number;
      identity: Pick<
        DraftSaveResult,
        'draftId' | 'threadId' | 'persistence'
      > & { inboxId?: string };
    }
  /** The server rejected a save or delete deterministically. */
  | { type: 'rejected'; epoch: number; code: DraftPersistFailureCode }
  /** An authoritative cancellation makes a schedule-locked draft editable. */
  | { type: 'schedule-cancelled' }
  | { type: 'retry' }
  /** The draft has no content left; its row was (or is being) deleted. */
  | { type: 'emptied' }
  /** The composer dropped its draft: sent, discarded, or superseded. */
  | { type: 'reset' };

const FRESH: Omit<DraftSessionState, 'epoch'> = {
  identity: { kind: 'none' },
  policy: { kind: 'autosaving' },
};

/**
 * A thread's draft snapshot remains the replacement baseline if the separate
 * cache lookup misses it. An explicit queued result is still a local handle:
 * its first committed save must not look like a deleted draft being replaced.
 * This only identifies the seed; it does not promote a live session for REST.
 */
export function serverDraftSeedId(
  threadDraftId: string | undefined,
  saved:
    | {
        draft?: { db_id: string };
        persistence: 'committed' | 'queued';
      }
    | undefined
): string | undefined {
  if (!saved) return threadDraftId;
  return saved.persistence === 'committed' ? saved.draft?.db_id : undefined;
}

export function initialDraftSession(seed?: {
  draftId?: string | null;
  threadId?: string | null;
  persistence?: 'committed' | 'queued';
  inboxId?: string;
}): DraftSessionState {
  return reduceDraftSession(
    { ...FRESH, epoch: 0 },
    { type: 'seeded', ...seed }
  );
}

/** Pure transition; every rule the composers rely on lives here. */
export function reduceDraftSession(
  state: DraftSessionState,
  event: DraftSessionEvent
): DraftSessionState {
  return match(event)
    .returnType<DraftSessionState>()
    .with({ type: 'seeded' }, (event) => {
      return {
        ...state,
        identity: event.draftId
          ? {
              kind: event.persistence === 'queued' ? 'handle' : 'server',
              queued: event.persistence === 'queued',
              draftId: event.draftId,
              threadId: event.threadId ?? undefined,
              inboxId: event.inboxId,
            }
          : { kind: 'none' },
        policy: { kind: 'autosaving' },
        epoch: state.epoch + 1,
      };
    })
    .with({ type: 'minted' }, (event) => {
      if (state.identity.kind !== 'none') return state;
      return {
        ...state,
        identity: {
          kind: 'handle',
          draftId: event.draftId,
          threadId: event.threadId,
          queued: false,
        },
      };
    })
    .with({ type: 'saved' }, (event) => {
      if (event.epoch !== state.epoch) return state;
      const draftId = event.identity.draftId ?? currentDraftId(state);
      if (!draftId) return state;
      const threadId = event.identity.threadId ?? currentThreadId(state);
      const inboxId =
        event.identity.inboxId ??
        (state.identity.kind === 'none' ? undefined : state.identity.inboxId);
      if (event.identity.persistence === 'queued') {
        // Durable locally under the caller's handles; the server has not
        // confirmed them. A server id stays a server id.
        return state.identity.kind === 'server'
          ? { ...state, identity: { ...state.identity, queued: true } }
          : {
              ...state,
              identity: {
                kind: 'handle',
                draftId,
                threadId,
                inboxId,
                queued: true,
              },
            };
      }
      return {
        ...state,
        identity: { kind: 'server', draftId, threadId, inboxId, queued: false },
      };
    })
    .with({ type: 'rejected' }, (event) => {
      // Being sent is final: no later rejection replaces that verdict.
      if (event.epoch !== state.epoch || alreadySent(state)) return state;
      if (event.code === 'DRAFT_ALREADY_SENT') {
        // Sent from another device. Nothing in flight may adopt or save into
        // the sent draft, and nothing autosaves until the composer has kept
        // the text the sent message lacks as a new draft, or dropped its
        // draft. The identity stays so the composer can read what was sent.
        return {
          ...state,
          policy: { kind: 'latched', code: event.code },
          epoch: state.epoch + 1,
        };
      }
      return { ...state, policy: { kind: 'latched', code: event.code } };
    })
    .with({ type: 'retry' }, () => ({
      ...state,
      policy: { kind: 'autosaving' as const },
    }))
    .with({ type: 'schedule-cancelled' }, () => {
      if (state.policy.kind !== 'latched' || state.policy.code !== 'INVALID')
        return state;
      return {
        ...state,
        policy: { kind: 'autosaving' },
        epoch: state.epoch + 1,
      };
    })
    .with({ type: 'emptied' }, { type: 'reset' }, () => {
      // A fresh draft: nothing in flight belongs to it, and a rejection
      // latched against the previous content must not keep it from saving.
      return { ...FRESH, epoch: state.epoch + 1 };
    })
    .exhaustive();
}

function alreadySent(state: DraftSessionState) {
  return (
    state.policy.kind === 'latched' &&
    state.policy.code === 'DRAFT_ALREADY_SENT'
  );
}
function currentDraftId(state: DraftSessionState) {
  return state.identity.kind === 'none' ? undefined : state.identity.draftId;
}
function currentThreadId(state: DraftSessionState) {
  return state.identity.kind === 'none' ? undefined : state.identity.threadId;
}

export type DraftSession = ReturnType<typeof createDraftSession>;

/** Reactive holder for one composer's draft session. */
export function createDraftSession(seed?: {
  draftId?: string | null;
  threadId?: string | null;
  persistence?: 'committed' | 'queued';
  inboxId?: string;
}) {
  const [state, setState] = createSignal(initialDraftSession(seed));
  return {
    state,
    dispatch(event: DraftSessionEvent) {
      setState((current) => reduceDraftSession(current, event));
    },
    epoch: () => state().epoch,
    /** Whether `epoch`, captured before an await, predates a reset. */
    isStale: (epoch: number) => epoch !== state().epoch,
    identity: () => state().identity,
    draftId: () => currentDraftId(state()),
    threadId: () => currentThreadId(state()),
    inboxId: () => {
      const identity = state().identity;
      return identity.kind === 'none' ? undefined : identity.inboxId;
    },
    /** The server holds the draft under these ids, so any transport can address it. */
    serverConfirmed: () => {
      const identity = state().identity;
      return identity.kind === 'server' && !identity.queued;
    },
    autosaveAllowed: () => state().policy.kind === 'autosaving',
    /** The server refused a save because the draft was sent elsewhere. */
    alreadySent: () => alreadySent(state()),
  };
}

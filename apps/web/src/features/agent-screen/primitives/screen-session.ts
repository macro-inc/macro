import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type Accessor,
  batch,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import type { ScreenCapabilities } from '../context/screen-context';
import {
  afterBootWindow,
  afterConnectFailed,
  afterSessionEnded,
  BOOT_TIMEOUT_MS,
  type ControlLost,
  type NextStep,
  type RetryContext,
  type ScreenStatus,
  whileBooting,
} from '../core/screen-status';
import {
  type ViewerAttempt,
  viewerAttempt,
  viewerCloseReason,
} from '../transports/attempt-telemetry';
import type {
  ScreenActivity,
  ScreenError,
  ScreenErrorCode,
  ScreenFrameSize,
  ScreenInputEvent,
  ScreenRect,
  ScreenSession,
  ScreenState,
  ScreenTransportKind,
} from '../transports/types';
import { holdTabDrive, tabDrives } from './tab-drives';

/** A connection that drops sooner than this after going live is flapping. */
const FLAPPING_MS = 10_000;

/**
 * For this long after a steady connection drops, its first `QUICK_RETRIES`
 * come at most 2 s apart (`RetryContext.recentlyLive`): a blip in the tunnel
 * recovers in seconds rather than waiting out the backoff.
 */
const RECENTLY_LIVE_WINDOW_MS = 60_000;

/**
 * While asleep and shown, how often the viewer checks whether the computer
 * is on again (turned on by someone else): one ticket each. Every 10 s for
 * the first two minutes, then once a minute, so several asleep tabs stay
 * well under the per-person ticket budget.
 */
const ASLEEP_RECHECK_MS = 10_000;
const ASLEEP_RECHECK_LATER_MS = 60_000;
const ASLEEP_QUICK_WINDOW_MS = 120_000;

/** Marks the previous connection's frame, kept on screen until the next is live. */
const LAST_PICTURE_ATTRIBUTE = 'data-screen-last-picture';

export type ScreenSessionOptions = {
  harnessId: string;
  /** Manage on the computer: connect with a drive ticket so Take over needs no reconnect. */
  canDrive: Accessor<boolean>;
  /**
   * Whether `canDrive` is known yet (the harness list has loaded). The first
   * ticket waits for it, so an owner never starts on a view ticket.
   */
  accessKnown: Accessor<boolean>;
  /**
   * The harness list had this computer and has since dropped it: it was
   * deleted. The session ends as `deleted` without minting a ticket, and
   * drops a connection it has.
   */
  deleted?: Accessor<boolean>;
  /**
   * This view takes over from another view of the same viewer that was
   * driving (a pop-out): once live, take the lease it left behind.
   */
  continueDriving?: boolean;
  /** The view's load flow (`useFlow().span`): the first connection is its phase. */
  parentSpan?: () => Span;
  transport: Accessor<ScreenTransportKind>;
  capabilities: ScreenCapabilities;
  /** The guest's clipboard changed while this viewer drives (`createGuestClipboard`). */
  onGuestClipboard?: (text: string) => void;
};

type SessionStore = {
  status: ScreenStatus;
  frame: ScreenFrameSize | undefined;
  server: ScreenState | undefined;
  /** Take over sent, waiting for the server's state to name us. */
  takingOver: boolean;
  /** How many times the person clicked Take over here (not resumes). */
  takeOvers: number;
  /** The last error the server reported on an open socket. */
  notice: ScreenError | undefined;
  /**
   * This viewer drove and no longer does, without letting go itself, and
   * hasn't acted on it yet. `drop`: its connection ended (a drop, a server
   * restart, a transport switch), and it hasn't seen the server confirm it
   * still holds the lease; the drive is won back if the lease is still its
   * own. `lapse`: the server let the lease go (no input for a while) or gave
   * it to someone else on a live connection. Cleared by Take over, Hand
   * back, a dismissal, or the server confirming the lease; never silently.
   */
  controlLost: 'drop' | 'lapse' | undefined;
  /**
   * Why a drive lapsed, when the server said: the agent couldn't be kept
   * paused, so it took the computer back (`agentNotPausable` mid-drive).
   */
  lapseReason: 'agentNotPausable' | undefined;
  /**
   * The stage still shows the last connection's picture (greyed out while
   * not live). False until a connection went live, and once the stage is
   * cleared by a connect that keeps nothing (the first, a manual retry). A
   * final end leaves it under its overlay.
   */
  lastPicture: boolean;
};

/**
 * One viewer's connection to an agent computer's screen: tickets, the
 * transport session, reconnects, and the driver lease as the server reports
 * it. The view mounts the media element and hands it over with `attach`.
 *
 * Owners and admins connect with a drive ticket from the start, so taking
 * over is one control message; everyone else connects to view.
 */
export function createScreenSession(options: ScreenSessionOptions) {
  const [store, setStore] = createStore<SessionStore>({
    status: { kind: 'connecting' },
    frame: undefined,
    server: undefined,
    takingOver: false,
    takeOvers: 0,
    notice: undefined,
    controlLost: options.continueDriving ? 'drop' : undefined,
    lapseReason: undefined,
    lastPicture: false,
  });

  let element: HTMLElement | undefined;
  let session: ScreenSession | undefined;
  let retryTimer: ReturnType<typeof setTimeout> | undefined;
  // Each connect attempt has its own generation; a late result from an older
  // one is dropped.
  let generation = 0;
  const journey = crypto.randomUUID();
  let activeAttempt: ViewerAttempt | undefined;
  let disposed = false;
  /** The mode of the ticket the current connection was opened with. */
  let connectedMode: 'view' | 'drive' | undefined;
  let firstConnect = true;
  /** Abandons the connect in flight, if any (see `ScreenTransport.connect`). */
  let pendingConnect: AbortController | undefined;
  /** When the current connection went live, to tell a flapping one apart. */
  let liveSince: number | undefined;
  /** When the view last fell asleep, for the asleep checks' back-off. */
  let asleepSince: number | undefined;
  /** When the last steady (not flapping) connection dropped. */
  let steadyDroppedAt: number | undefined;
  /** Quick retries used since that drop (`QUICK_RETRIES` at most). */
  let quickUsed = 0;
  /**
   * Until when the computer is booting (turned on here, or woken by the
   * server): failures to reach it are the boot, not drops (`whileBooting`).
   */
  let bootUntil: number | undefined;
  const booting = () => bootUntil !== undefined && Date.now() < bootUntil;
  /** Whether this person turned the computer on: the copy says so. */
  let turnedOnHere = false;
  /** Tries since the boot began (`BOOT_RETRY_DELAYS_MS`). */
  let bootTries = 0;
  const startBoot = () => {
    bootUntil = Date.now() + BOOT_TIMEOUT_MS;
    bootTries = 0;
  };
  const endBoot = (
    outcome: 'live' | 'boot_timeout' | 'power_failed' | 'ended'
  ) => {
    if (bootUntil === undefined) return;
    if (turnedOnHere) record('computer.screen.turn_on', { outcome });
    bootUntil = undefined;
    turnedOnHere = false;
    bootTries = 0;
  };
  const wakingStatus = (): Extract<ScreenStatus, { kind: 'waking' }> =>
    turnedOnHere ? { kind: 'waking', turningOn: true } : { kind: 'waking' };
  const retryContext = (lastError?: ScreenErrorCode): RetryContext => ({
    recentlyLive:
      steadyDroppedAt !== undefined &&
      Date.now() - steadyDroppedAt < RECENTLY_LIVE_WINDOW_MS,
    quickUsed,
    lastError,
    afterRateLimit:
      store.status.kind === 'reconnecting' && store.status.rateLimited === true,
  });
  /** Set by a pop-out: the lease goes with the view that replaces this one. */
  let leaseCarriedAway = false;
  /** Stop already handed back; closing must not do it twice. */
  let handedBackOnLeaving = false;
  /** The tab was hidden at some point since the current connection opened. */
  let hiddenSinceOpen = false;
  /** This tab let go of its drive itself: the lease leaving isn't a loss. */
  let handedBackHere = false;
  /**
   * A hand-back sent and not yet seen through: the lease still ours. A drop
   * meanwhile must not win the drive back; the next connection sends the
   * hand-back again instead.
   */
  let pendingHandBack:
    | { note: string | null; leaseId: string | null | undefined }
    | undefined;
  /** The connection (generation) the pending hand-back was last sent on. */
  let handBackSentOn: number | undefined;
  const finishHandBack = () => {
    // Until this connection says whose lease it is, nothing is known.
    if (!pendingHandBack || !session || !store.server) return;
    // Only the drive this tab handed back: a newer one the same person took
    // (another tab) is theirs to keep.
    const lease = store.server.leaseId;
    const handedBack = pendingHandBack.leaseId;
    const sameLease =
      handedBack == null || lease == null || lease === handedBack;
    if (!ownLease() || !sameLease) {
      pendingHandBack = undefined;
      return;
    }
    if (handBackSentOn === generation) return;
    handBackSentOn = generation;
    record('computer.screen.hand_back', { reason: 'resent' });
    session.handBack(
      pendingHandBack.note,
      pendingHandBack.leaseId ?? undefined
    );
  };
  /**
   * The lease this tab drove when its connection dropped: only that one is
   * won back, never one the same person took over in another tab meanwhile.
   * Undefined when unknown (a pop-out, an older harness).
   */
  let droppedLease: string | null | undefined;
  /** Releases keys and buttons held in the guest (the input controller's). */
  let releaseInput: () => void = () => {};
  const [attached, setAttached] = createSignal(false);

  /**
   * One span per connection, from its ticket until it ends (never one for
   * the whole view): the first is a phase of the view's load flow when there
   * is one, later ones (reconnects) start their own traces. What happens on a
   * connection (take over, hand back, errors) is an event on it.
   */
  let connectionSpan: Span | undefined;
  const endConnectionSpan = (outcome: string) => {
    connectionSpan?.setAttr('computer.screen.outcome', outcome);
    connectionSpan?.end();
    connectionSpan = undefined;
  };
  /** An event on the current connection, or a span of its own between them. */
  const record = (
    name: string,
    attributes?: Record<string, string | boolean>
  ) => {
    if (connectionSpan) {
      connectionSpan.event(name, attributes);
      return;
    }
    const span = Telemetry.span(name, {
      attributes: { 'harness.id': options.harnessId, ...attributes },
    });
    span.end();
  };

  /**
   * Ends the current connection and clears the stage. `keepPicture` (a
   * reconnect) leaves a dropped connection's frame on top of the next one's
   * until that one is live, so "Showing the last picture" holds.
   */
  const teardown = (keepPicture = false) => {
    activeAttempt?.finish('canceled');
    activeAttempt = undefined;
    pendingConnect?.abort();
    pendingConnect = undefined;
    session?.close();
    session = undefined;
    if (!element) return;
    if (!keepPicture || !store.lastPicture) {
      element.replaceChildren();
      setStore('lastPicture', false);
      return;
    }
    for (const child of Array.from(element.children)) {
      if (!(child instanceof HTMLElement)) continue;
      if (child.hasAttribute(LAST_PICTURE_ATTRIBUTE)) continue;
      child.setAttribute(LAST_PICTURE_ATTRIBUTE, '');
      child.style.position = 'absolute';
      child.style.inset = '0';
    }
  };

  /** The new connection is live: the kept picture gives way to it. */
  const dropLastPicture = () => {
    for (const kept of Array.from(
      element?.querySelectorAll(`[${LAST_PICTURE_ATTRIBUTE}]`) ?? []
    ))
      kept.remove();
  };

  /**
   * Leaving on purpose while driving (closing the pane, Stop) hands back
   * first, so the agent resumes at once instead of waiting out the lease. A
   * new connection does not: it keeps the lease through `controlLost` and
   * `resumeDriving`, and an unplanned drop keeps the lease's grace.
   */
  const handBackIfDriving = () => {
    if (!session || !drivingMe() || leaseCarriedAway || handedBackOnLeaving)
      return;
    handedBackOnLeaving = true;
    handedBackHere = true;
    record('computer.screen.hand_back', { reason: 'leaving' });
    releaseInput();
    session.handBack(null, store.server?.leaseId ?? undefined);
  };

  const apply = (
    next: NextStep,
    nextAttempt: number,
    lastError?: ScreenErrorCode
  ) => {
    let step = next;
    let attempt = nextAttempt;
    if (booting()) {
      step = whileBooting(next, wakingStatus(), {
        bootTry: bootTries,
        lastError,
      });
      // A boot's tries don't count towards the reconnect backoff.
      if (step !== next) {
        bootTries += 1;
        attempt = 0;
      }
    } else if (bootUntil !== undefined) {
      step = afterBootWindow(next, lastError);
      if (step !== next) endBoot('boot_timeout');
    }
    // Any final end closes the boot, and a hand-back in flight: Try again
    // starts fresh. Only a drop carries them to the next connection.
    if (step.kind === 'show') {
      endBoot('ended');
      pendingHandBack = undefined;
    }
    // Over for good (stopped, revoked, refused, gave up, asleep): there is no
    // drive to win back, the keyboard goes back to the app, and a transient
    // notice ("Reconnecting…") no longer applies.
    setStore({
      status: step.status,
      takingOver: false,
      ...(step.kind === 'show'
        ? { controlLost: undefined, notice: undefined }
        : {}),
    });
    if (step.status.kind !== 'asleep') asleepSince = undefined;
    else asleepSince ??= Date.now();
    if (step.kind === 'show') {
      record('computer.screen.status', { status: step.status.kind });
      clearTimeout(retryTimer);
      if (step.status.kind === 'asleep') scheduleAsleepCheck();
      return;
    }
    if (step.quick) quickUsed += 1;
    clearTimeout(retryTimer);
    retryTimer = setTimeout(
      () => fireAndForget(connect(attempt), 'agent-screen.reconnect'),
      step.delayMs
    );
  };

  async function connect(attempt: number) {
    if (disposed || !element) return;
    if (options.deleted?.()) {
      showDeleted();
      return;
    }
    const current = ++generation;
    const target = element;
    forgetServer();
    teardown(store.status.kind === 'reconnecting');
    // A new connection can be left (and handed back) again.
    handedBackOnLeaving = false;
    const abandon = new AbortController();
    pendingConnect = abandon;

    const transportKind = options.transport();
    const mode = options.canDrive() ? 'drive' : 'view';
    connectedMode = mode;
    endConnectionSpan('replaced');
    const parent = firstConnect ? options.parentSpan?.() : undefined;
    firstConnect = false;
    connectionSpan = parent
      ? parent.span('computer.screen.connection')
      : Telemetry.span('computer.screen.connection');
    connectionSpan.setAttr('harness.id', options.harnessId);
    const connectSpan = connectionSpan.span('computer.screen.connect');
    connectSpan.setAttr('harness.id', options.harnessId);
    connectSpan.setAttr('screen.transport', transportKind);
    connectSpan.setAttr('screen.mode', mode);
    connectSpan.setAttr('screen.attempt', attempt);
    const trace = viewerAttempt(connectSpan, journey, current);
    activeAttempt = trace;
    if (booting()) connectSpan.setAttr('screen.booting', true);

    const ticket = await options.capabilities
      .requestTicket(
        {
          harnessId: options.harnessId,
          transport: transportKind,
          surface: 'desktop',
          mode,
        },
        connectSpan
      )
      .catch((error: unknown) => {
        trace.finish('ticket_failed');
        throw error;
      });
    if (current !== generation || disposed) return;
    if (ticket.isErr()) {
      connectSpan.setAttr('screen.ticket_failure', ticket.error);
      // Unknown to the harness: deleted, filtered like the list's drop.
      if (ticket.error === 'notFound') markDeletedOnView();
      trace.finish('ticket_failed');
      endConnectionSpan(`ticket_${ticket.error}`);
      apply(
        afterConnectFailed(ticket.error, attempt, retryContext()),
        attempt + 1
      );
      return;
    }

    trace.milestone('ticket_issued');
    let connected = false;
    // The server ended this attempt itself (computer off, access revoked):
    // that end is what the viewer shows, not the connect's later rejection.
    let endedByServer = false;
    // The server's last error on this socket, read when it ends.
    let lastError: ScreenErrorCode | undefined;
    try {
      const transport = options.capabilities.transport(transportKind);
      const opened = await transport.connect(
        target,
        ticket.value,
        {
          onState: (state) => {
            if (current !== generation) return;
            const ours = state.driver?.isYou === true;
            const driving = ours && state.drivingHere !== false;
            // This tab drove and the lease went elsewhere without a hand-back
            // from here: it lapsed, or someone took it. Not when the same
            // person moved it to another tab of theirs on purpose.
            const lapsed = drivingMe() && !driving && !ours && !handedBackHere;
            if (driving) handedBackHere = false;
            // Driving again, or someone else drives now: the agent having the
            // computer back is no longer the news.
            if (driving || (state.driver && !ours))
              setStore('lapseReason', undefined);
            // One update, so a lease being taken back never shows as lost.
            batch(() => {
              setStore({
                server: state,
                takingOver: store.takingOver && !driving,
                // The server kept (or gave back) our lease.
                controlLost: driving
                  ? undefined
                  : lapsed
                    ? 'lapse'
                    : store.controlLost,
              });
              resumeDriving();
              finishHandBack();
              // Until the first frame, say the computer is waking while it is
              // (and while a boot this viewer waits on lasts).
              if (store.status.kind !== 'live') {
                // Whole values: `setStore('status', …)` would merge into the
                // previous status and keep its fields.
                if (state.waking) {
                  if (bootUntil === undefined) startBoot();
                  setStore({ status: wakingStatus() });
                } else if (store.status.kind === 'waking' && !turnedOnHere)
                  // The server's wake is done; one turned on here waits for
                  // the picture.
                  setStore({ status: { kind: 'connecting' } });
              }
            });
          },
          onFrameSize: (size) => {
            if (current === generation) setStore('frame', size);
          },
          onClipboard: (text) => {
            // The harness sends it only to the driver; a late one from a
            // drive that just ended goes nowhere.
            if (current === generation && drivingMe())
              options.onGuestClipboard?.(text);
          },
          onError: (error) => {
            if (current !== generation) return;
            record('computer.screen.error', { code: error.code });
            lastError = error.code;
            // Its own end state, with Try again (see `afterSessionEnded`).
            if (error.code === 'tooManySockets') return;
            // The drive handed back had already ended (or moved on): nothing
            // to hand back, no banner; the fresh state that follows says who
            // drives now.
            if (error.code === 'staleHandBack') {
              pendingHandBack = undefined;
              return;
            }
            // A screen not reachable yet is the boot, which the view shows.
            if (
              booting() &&
              (error.code === 'tunnelFailed' ||
                error.code === 'sourceUnavailable')
            )
              return;
            // An error answering the take-back of a dropped drive ends the
            // resume: the lease stays where it is, and the view offers the
            // ordinary Take over here instead of holding the keyboard.
            const resumeRefused =
              store.takingOver && store.controlLost === 'drop';
            // Mid-drive, `agentNotPausable` ends the drive (the agent couldn't
            // be kept paused): the reason for the lapse that comes with it,
            // before or after, not a refused take-over.
            if (
              error.code === 'agentNotPausable' &&
              (drivingMe() || store.controlLost === 'lapse')
            ) {
              setStore({ lapseReason: 'agentNotPausable', takingOver: false });
              return;
            }
            setStore({
              notice: error,
              takingOver: false,
              ...(resumeRefused ? { controlLost: undefined } : {}),
            });
          },
          onEnded: (reason) => {
            // Once per connection, whatever its transport reports.
            if (current !== generation || endedByServer) return;
            endedByServer = true;
            trace.finish(viewerCloseReason(reason));
            record('computer.screen.ended', { reason });
            endConnectionSpan(reason);
            session = undefined;
            // A session that stayed live a while starts its retries afresh,
            // quickly for a while; one that keeps dropping right after going
            // live counts on.
            if (connected && flapping()) connected = false;
            if (connected) {
              steadyDroppedAt = Date.now();
              quickUsed = 0;
            }
            // `idle` waits for the tab to be shown only when it went unseen.
            // Shown all along, the heartbeat didn't get through (a blocked
            // page): a failure like any other, retried with backoff and a cap
            // rather than at once and forever.
            const unseen =
              hiddenSinceOpen || document.visibilityState !== 'visible';
            const step = afterSessionEnded(
              reason === 'idle' && !unseen ? 'error' : reason,
              connected ? 0 : attempt,
              retryContext(lastError)
            );
            // One update: nothing (the keyboard, the controls) may see the
            // in-between of "ended" before "reconnecting".
            batch(() => {
              forgetServer();
              apply(step, connected ? 1 : attempt + 1, lastError);
            });
            reconnectIfShown();
          },
        },
        abandon.signal,
        trace
      );
      if (pendingConnect === abandon) pendingConnect = undefined;
      if (current !== generation || disposed) {
        opened.close();
        return;
      }
      session = opened;
      connected = true;
      liveSince = Date.now();
      hiddenSinceOpen = document.visibilityState !== 'visible';
      dropLastPicture();
      endBoot('live');
      asleepSince = undefined;
      batch(() => {
        setStore({
          status: { kind: 'live' },
          notice: undefined,
          lastPicture: true,
        });
        resumeDriving();
        finishHandBack();
      });
    } catch {
      trace.finish('socket_error');
      if (current !== generation || endedByServer) return;
      endConnectionSpan('connect_failed');
      apply(
        afterConnectFailed('failed', attempt, retryContext(lastError)),
        attempt + 1,
        lastError
      );
    }
  }

  /** Went live less than `FLAPPING_MS` ago: the drop doesn't reset retries. */
  function flapping() {
    return liveSince !== undefined && Date.now() - liveSince < FLAPPING_MS;
  }

  /** Ended for going unwatched: comes back as soon as the tab is shown. */
  function reconnectIfShown() {
    if (disposed || document.visibilityState !== 'visible') return;
    if (store.status.kind !== 'ended' || store.status.reason !== 'idle') return;
    record('computer.screen.reconnect_shown');
    retry();
  }
  /**
   * Asleep, and turned on elsewhere (an owner, an agent): check again now
   * and then while the tab is shown, and connect on its own once it's on.
   * The view stays asleep meanwhile: no Connecting flash.
   */
  function scheduleAsleepCheck() {
    clearTimeout(retryTimer);
    if (document.visibilityState !== 'visible') return;
    const asleepFor = Date.now() - (asleepSince ?? Date.now());
    retryTimer = setTimeout(
      checkAsleep,
      asleepFor < ASLEEP_QUICK_WINDOW_MS
        ? ASLEEP_RECHECK_MS
        : ASLEEP_RECHECK_LATER_MS
    );
  }
  function checkAsleep() {
    if (disposed || store.status.kind !== 'asleep') return;
    if (document.visibilityState !== 'visible') return;
    record('computer.screen.asleep_check');
    fireAndForget(connect(0), 'agent-screen.asleep-check');
  }

  function onVisibilityChange() {
    if (document.visibilityState !== 'visible') hiddenSinceOpen = true;
    reconnectIfShown();
    // Shown again while asleep: check at once rather than wait a round.
    if (store.status.kind === 'asleep') {
      if (document.visibilityState === 'visible') checkAsleep();
      else clearTimeout(retryTimer);
    }
  }
  document.addEventListener('visibilitychange', onVisibilityChange);

  // Closing or reloading the browser tab never runs `onCleanup`: hand back
  // on the way out too, so the agent needn't wait out the lease.
  const handBackOnPageHide = () => {
    handBackIfDriving();
    activeAttempt?.finish('canceled');
  };
  window.addEventListener('pagehide', handBackOnPageHide);

  /** One outcome on the view's load flow for every way of finding it deleted. */
  function markDeletedOnView() {
    options.parentSpan?.().setAttr('computer.screen.outcome', 'deleted');
  }

  /**
   * The computer is gone: nothing to connect to again. Ends what is open
   * (the connection's outcome says why), a retry waiting to run, and a
   * connect in flight.
   */
  function showDeleted() {
    if (disposed) return;
    if (store.status.kind === 'ended' && store.status.reason === 'deleted')
      return;
    clearTimeout(retryTimer);
    generation += 1;
    teardown();
    markDeletedOnView();
    batch(() => {
      setStore('server', undefined);
      apply({ kind: 'show', status: { kind: 'ended', reason: 'deleted' } }, 0);
    });
    endConnectionSpan('deleted');
  }

  function retry() {
    clearTimeout(retryTimer);
    pendingHandBack = undefined;
    setStore({ status: { kind: 'connecting' } });
    fireAndForget(connect(0), 'agent-screen.connect');
  }

  onCleanup(() => {
    document.removeEventListener('visibilitychange', onVisibilityChange);
    window.removeEventListener('pagehide', handBackOnPageHide);
    handBackIfDriving();
    disposed = true;
    // Late results from any attempt in flight are dropped from here on.
    generation += 1;
    clearTimeout(retryTimer);
    teardown();
    endConnectionSpan('closed');
  });

  // The first connect waits for the element and for access to be known.
  createEffect(
    on(
      () => attached() && options.accessKnown(),
      (ready, wasReady) => {
        if (ready && !wasReady)
          fireAndForget(connect(0), 'agent-screen.connect');
      }
    )
  );

  createEffect(
    on(
      () => options.deleted?.() ?? false,
      (deleted) => {
        if (deleted) showDeleted();
      }
    )
  );

  // Access that arrives (or grows to Manage) after a view connection: take a
  // drive ticket, so Take over is one message rather than driveNotAllowed.
  // Also when Manage came while that connection was still opening: the
  // upgrade waits for it to be live.
  createEffect(
    on(
      () => options.canDrive() && store.status.kind === 'live',
      (upgrade) => {
        if (!upgrade || connectedMode !== 'view') return;
        record('computer.screen.upgrade_to_drive');
        fireAndForget(connect(0), 'agent-screen.connect');
      },
      { defer: true }
    )
  );

  const ownLease = () => {
    return store.server?.driver?.isYou === true;
  };

  /** This tab drives: the lease is ours and accepts this socket's input. */
  const drivingMe = () => ownLease() && store.server?.drivingHere !== false;

  /** The lease is ours, on another socket: another tab, or an older connection. */
  const leaseOnOtherSocket = () =>
    ownLease() && store.server?.drivingHere === false;

  // Tell this tab's other views of the computer that the drive is here.
  createEffect(() => {
    const lease = drivingMe() ? store.server?.leaseId : undefined;
    if (lease) onCleanup(holdTabDrive(lease));
  });

  /**
   * We hold the lease from another view of this tab (the teammate panel's
   * picture beside the screen's split): still this tab, never "another tab".
   */
  const drivingInThisTab = () => {
    const lease = store.server?.leaseId;
    return leaseOnOtherSocket() && !!lease && tabDrives(lease);
  };

  /**
   * We hold the lease from another tab. Not while resuming: then the other
   * socket is this tab's own dropped one, and the lease is about to move here.
   */
  const drivingElsewhere = () =>
    leaseOnOtherSocket() && !resumingDrive() && !drivingInThisTab();

  /**
   * This tab was driving when its connection ended (a drop, a reload of the
   * socket, a transport switch). Once the new connection is live, take the
   * lease back for it, unless someone else has it meanwhile: the old
   * socket's lease would otherwise show "You're driving" while dropping input.
   */
  function resumeDriving() {
    if (store.controlLost !== 'drop' || !session) return;
    if (store.status.kind !== 'live') return;
    if (store.takingOver) return;
    if (!store.server || !options.canDrive()) return;
    if (drivingMe()) {
      setStore('controlLost', undefined);
      return;
    }
    // Only a lease that is still ours: when it is free, someone (perhaps us,
    // from another tab) handed back on purpose, and the banner offers it.
    if (!leaseOnOtherSocket()) return;
    // And still the same drive: a new one is the person's other tab, where
    // they took over meanwhile; taking it from there would steal it.
    // The view then says "You're driving in another tab", with Take over here.
    if (!sameLeaseAsDropped()) {
      setStore('controlLost', undefined);
      return;
    }
    record('computer.screen.resume_driving');
    // `controlLost` stays until the server answers: the drive is still
    // being won back (`resumingDrive`).
    setStore({ takingOver: true, notice: undefined });
    session.takeOver();
  }

  /**
   * The server state belongs to the connection that reported it: when that
   * connection ends, nobody is known to drive until the next one says so. If
   * it was us, remember it so the view can say so (`controlLost`).
   */
  function forgetServer() {
    if (!store.server) return;
    // Handing back is letting go, even if the drop came first.
    const wasDriving = drivingMe() && !pendingHandBack;
    if (wasDriving) {
      record('computer.screen.control_lost');
      droppedLease = store.server.leaseId;
    }
    setStore({
      server: undefined,
      takingOver: false,
      controlLost: store.controlLost ?? (wasDriving ? 'drop' : undefined),
    });
  }

  /**
   * The viewer keeps the keyboard (keys swallowed, never the app's hotkeys)
   * while it drives, while it wins back a drive a drop interrupted, and after
   * a drive ended without the person letting go, until they act on the
   * banner: meanwhile they may still be typing at the remote computer.
   */
  const holdsKeyboard = () =>
    drivingMe() || resumingDrive() || controlLost()?.kind === 'released';

  /**
   * A drive this tab lost to a drop is being won back: from the end, through
   * reconnecting, until the new connection says whose lease it is (and while
   * taking it back).
   */
  const resumingDrive = () =>
    store.controlLost === 'drop' &&
    options.canDrive() &&
    (!store.server || store.takingOver || leaseOnOtherSocket());

  /** The lease on the other socket is the drive this tab dropped. */
  function sameLeaseAsDropped() {
    const lease = store.server?.leaseId;
    // Unknown on either side (older harness, pop-out): as before, ours.
    if (droppedLease == null || lease == null) return true;
    return lease === droppedLease;
  }

  const controlLost = (): ControlLost | undefined => {
    if (!store.controlLost) return undefined;
    const status = store.status.kind;
    if (
      resumingDrive() ||
      status === 'reconnecting' ||
      status === 'connecting' ||
      status === 'waking'
    ) {
      return { kind: 'reconnecting' };
    }
    if (status !== 'live' || !store.server || drivingMe()) return undefined;
    return {
      kind: 'released',
      driver: store.server.driver,
      reconnected: store.controlLost === 'drop',
      reason: store.controlLost === 'lapse' ? store.lapseReason : undefined,
    };
  };

  /**
   * The agent's status line, while the picture is live: a dropped connection's
   * line may be old by the time it comes back.
   */
  const activity = (): ScreenActivity | undefined => {
    if (store.status.kind !== 'live') return undefined;
    return store.server?.activity ?? undefined;
  };

  /**
   * Nobody drives and this viewer may: a click or key on the picture offers
   * to take over (`createTakeOverPrompt`).
   */
  const offersTakeOver = () =>
    store.status.kind === 'live' &&
    !!store.server &&
    store.server.driver === null &&
    !store.takingOver &&
    !resumingDrive() &&
    options.canDrive();

  return {
    store,
    activity,
    drivingMe,
    drivingElsewhere,
    drivingInThisTab,
    offersTakeOver,
    controlLost,
    holdsKeyboard,
    resumingDrive,
    /** A notice of the viewer's own, in the line the server's errors use. */
    showNotice(notice: ScreenError) {
      setStore('notice', notice);
    },
    /** The person read the control-lost banner and closed it. */
    dismissControlLost() {
      setStore('controlLost', undefined);
    },
    /** The element the transport renders into; connecting starts here. */
    attach(next: HTMLElement) {
      element = next;
      setAttached(true);
    },
    /** Try again now: after giving up. */
    retry,
    /**
     * This person is turning the computer on: say so at once, and until it
     * boots (or `BOOT_TIMEOUT_MS`) treat failures to reach it as the boot.
     */
    turningOn() {
      clearTimeout(retryTimer);
      startBoot();
      turnedOnHere = true;
      record('computer.screen.turn_on', { outcome: 'requested' });
      setStore({ status: wakingStatus(), notice: undefined });
    },
    /** The computer took the power-on: connect, still showing it waking. */
    turnedOn() {
      clearTimeout(retryTimer);
      fireAndForget(connect(0), 'agent-screen.connect');
    },
    /** The power-on failed: back to asleep, with Turn on again. */
    turnOnFailed() {
      endBoot('power_failed');
      setStore({ status: { kind: 'asleep' } });
    },
    sendInput(event: ScreenInputEvent) {
      if (drivingMe()) session?.sendInput(event);
    },
    takeOver() {
      if (!session || !options.canDrive()) return;
      record('computer.screen.take_over');
      // Driving on: a hand-back that never landed is no longer wanted.
      pendingHandBack = undefined;
      setStore({
        takingOver: true,
        takeOvers: store.takeOvers + 1,
        notice: undefined,
        controlLost: undefined,
      });
      session.takeOver();
    },
    handBack(note: string | null) {
      record('computer.screen.hand_back', {
        has_note: note !== null,
      });
      setStore('controlLost', undefined);
      releaseInput();
      // Nothing to hand back once the lease is gone (a hand-back racing a
      // lapse): letting go is all that's left. (Holding Esc only hands back
      // while driving; after a lapse the banner's buttons let go.)
      if (!ownLease()) return;
      handedBackHere = true;
      pendingHandBack = { note, leaseId: store.server?.leaseId };
      handBackSentOn = generation;
      session?.handBack(note, store.server?.leaseId ?? undefined);
    },
    stop() {
      record('computer.screen.stop');
      handBackIfDriving();
      session?.stop();
    },
    /**
     * This view is being replaced by another of the same viewer (a pop-out):
     * don't hand back on the way out; the new view takes the lease over.
     */
    carryLeaseAway() {
      leaseCarriedAway = drivingMe();
      return leaseCarriedAway;
    },
    /** How to let go of keys and buttons held in the guest before handing back. */
    setInputReleaser(release: () => void) {
      releaseInput = release;
    },
    /**
     * A copy of a guest region, from a transport that draws where the app
     * can't read it (vnc); `undefined` from the others, whose canvas or video
     * the loupe reads directly.
     */
    snapshot(rect: ScreenRect): Promise<ImageBitmap | undefined> | undefined {
      return session?.snapshot?.(rect);
    },
  };
}

export type ScreenSessionController = ReturnType<typeof createScreenSession>;

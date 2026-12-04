/**
 * The handover property, checked on a finished run. Safety (S) holds over the
 * whole run; liveness (L) is checked after the quiet phase, when faults have
 * stopped and every live page has been visible and online for `QUIET_MS`.
 *
 * Each violation's `symptom` is the property and a coarse, schedule-independent
 * description of how it broke, so the same defect reached by many schedules
 * reads as one.
 *
 * S1 one engine has a database open at a time.
 * S2 a live page never drops its host, short of a newer build taking over, and
 *    never asks to reload without one.
 * S3 a write that reached the durable queue stays in it until an engine
 *    settles it, unless the database
 *    could not be read: then the page that queued it is told. No page is told
 *    otherwise, and the database is wiped only after an engine died in a page
 *    that went on, failed to open it or stopped answering.
 * S4 no older build opens the database after a newer one.
 * S5 a refused request says why, with an error code.
 * S6 nothing throws out of an event handler or a timer.
 * S7 a host says a queue settlement was written only when an engine wrote it.
 * S8 a head the server answered is out of the queue, so no page sends it again,
 *    unless the page that sent it went away first.
 * L1 every live page has its cache back: its host answers a read and takes a draft.
 * L2 an engine of the newest build is active while any page is live.
 * L3 every request a live page made has settled.
 * L4 a read or a draft a live page made settled within its bound of the
 *    page's visible time, answered or refused: 30 s for a read, 65 s for a
 *    draft. Hidden time does not count, since a hidden page's cache may be
 *    parked on purpose. Checked over the whole run, faults included.
 *
 * A frozen page is exempt from the L properties until it thaws; a page that asked
 * to reload for a newer build is exempt from L1, and does not count as live in L2.
 * While a frozen page's engine keeps the database's lock nobody else can open it:
 * L1 and L2 then only need the pages told (paused) and the coordinator trying.
 */
import { QUEUED_WRITE_TIMEOUT_MS } from '../host/read-availability';
import { DEFAULT_REQUEST_TIMEOUT_MS } from '../host/worker-host';
import { getOrCreateCacheScope } from '../scope';
import { databaseOwnerLockName } from '../worker/coordinator-protocol';
import type { CallOutcome, Page, World } from './world';

export type Violation = {
  symptom: string;
  detail: string;
};

/**
 * After the last fault, how long a page has to get its cache back (T in the
 * property). The code's own waits fit well inside it: the owner-lock budget
 * (about 11.4 s), the open deadline (20 s), the page backoff cap (30 s), the
 * recovery healthy window (60 s) and the engine's asset load (5 min).
 */
export const QUIET_MS = 6 * 60_000;

export function errorClass(error: unknown): string {
  if (!(error instanceof Error)) return typeof error;
  const code = (error as { errorCode?: unknown }).errorCode;
  const reason = (error as { unavailableReason?: unknown }).unavailableReason;
  return [
    error.name,
    typeof code === 'string' ? code : 'untyped',
    typeof reason === 'string' ? reason : undefined,
    typeof code === 'string' ? undefined : error.message,
  ]
    .filter((part) => part !== undefined)
    .join(':');
}

/** Whether a frozen engine, which nobody can end, has the database. */
const heldByFrozen = (world: World): boolean =>
  world.sim.locks
    .holders(databaseOwnerLockName(getOrCreateCacheScope()))
    .some(({ frozen }) => frozen);

/** How a page that should have its cache back does not. */
function cacheState(page: Page, probes: CallOutcome[]): string {
  const parts: string[] = [page.recovery.state()];
  if (page.stops.length > 0) parts.push(`stopped ${page.stops.join('+')}`);
  if (probes.length === 0) parts.push('probe read not made');
  for (const { kind, result, error } of probes) {
    if (result === undefined) parts.push(`probe ${kind} pending`);
    else if (result === 'error')
      parts.push(`probe ${kind} ${errorClass(error)}`);
  }
  return parts.join(', ');
}

/** What became of a queued write that is not in the queue any more. */
function lostBecause(world: World, admittedTo: string, scope: string): string {
  if (admittedTo !== scope)
    return world.engines.some(({ core }) => core?.serving === admittedTo)
      ? 'scope changed, old database still open'
      : 'scope changed';
  if (world.storage.database(admittedTo).wipes > 0) return 'database wiped';
  return 'removed';
}

const superseded = (error: unknown): boolean =>
  (error as { errorCode?: unknown } | undefined)?.errorCode ===
  'cache-superseded';

const exempt = (page: Page | undefined): boolean =>
  !page || page.closing || page.context.frozen;

const pageOf = (world: World, id: string): Page | undefined =>
  world.pages.find((page) => page.id === id);

function retirements(world: World): Violation[] {
  return world.retirements
    .filter(({ error }) => !superseded(error))
    .map(({ page, error, at }) => ({
      symptom: `S2:host retired on ${errorClass(error)}`,
      detail: `${page} at ${at}`,
    }));
}

function needlessReloads(world: World): Violation[] {
  return world.reloadRequests
    .filter((id) => {
      const build = pageOf(world, id)?.context.buildTime ?? 0;
      return !world.pages.some(({ context }) => context.buildTime > build);
    })
    .map((id) => ({
      symptom: 'S2:asked to reload without a newer build',
      detail: id,
    }));
}

function lostWrites(world: World): Violation[] {
  const scope = getOrCreateCacheScope();
  const { queue } = world.storage.database(scope);
  const neverStored = world.calls
    .filter(
      ({ kind, result, uuid }) =>
        kind === 'draft' &&
        result === 'ok' &&
        !world.storage.admitted.has(uuid ?? '')
    )
    .map(({ page }) => ({
      symptom: 'S3:accepted write never stored',
      detail: page,
    }));
  const { settled, unreadable } = world.storage;
  const lost = [...world.storage.admitted]
    .filter(
      ([uuid]) =>
        !queue.has(uuid) && !unreadable.has(uuid) && !settled.has(uuid)
    )
    .map(([uuid, admittedTo]) => ({
      symptom: `S3:queued write lost (${lostBecause(world, admittedTo, scope)})`,
      detail: uuid,
    }));
  return [...neverStored, ...lost];
}

/**
 * Pages whose queued write could not be read, and which were not told. One that
 * had been signed out, or had left its cache to a newer build, when the write
 * was lost has no host to ask.
 */
function untold(world: World): Violation[] {
  return world.calls
    .filter(({ page, uuid, issuedAt, issuedTick, moot }) => {
      const lost = world.storage.unreadable.get(uuid ?? '');
      if (moot || lost === undefined) return false;
      const asked = pageOf(world, page);
      if (!asked || exempt(asked)) return false;
      const signedOut =
        issuedTick < asked.sessionTick && asked.sessionTick < lost;
      const left =
        asked.reloadAskedAt !== undefined && asked.reloadAskedAt < lost;
      return (
        !signedOut && !left && !asked.queueResets.some((at) => at >= issuedAt)
      );
    })
    .map(({ page }) => ({
      symptom: 'S3:queued write lost and its page not told',
      detail: page,
    }));
}

/** Faults after which a page joins a coordinator anew. It cannot know what
 * became of the queue meanwhile, so it says that some may be gone. */
const REJOINS =
  /^(bfcache|crash-process|hang-coordinator|late-message|lose-coordinator|restart-coordinator)/;

function needlesslyTold(world: World): Violation[] {
  const excused = (fault: string) =>
    fault === 'corrupt-database' || REJOINS.test(fault);
  if (world.injected.some(excused)) return [];
  return world.calls
    .filter(({ page, uuid, result, settledAt }) => {
      if (!uuid || result !== 'ok' || settledAt === undefined) return false;
      // Chromium says a page is about to be frozen, and an owner that hears
      // it leaves as for the back-forward cache, to join anew when it thaws.
      // Only the reset that rejoin tells that page is excused.
      const told = pageOf(world, page);
      return told?.queueResets.some(
        (at, index) => at > settledAt && !told.rejoinResets.has(index)
      );
    })
    .map(({ page }) => ({
      symptom: 'S3:told the queue was lost, which was kept',
      detail: page,
    }));
}

/** The faults a coordinator answers by wiping the database. */
const WIPE_CAUSES =
  /^(crash-engine|fail-open|corrupt-database|require-reset|late-message)/;

function needlessWipes(world: World): Violation[] {
  if (world.injected.some((fault) => WIPE_CAUSES.test(fault))) return [];
  return [...world.storage.databases]
    .filter(([, { wipes }]) => wipes > 0)
    .map(([scope]) => ({
      symptom: 'S3:database wiped though no engine failed',
      detail: scope,
    }));
}

/** What a host answers when an engine wrote the settlement it was sent. */
const WRITTEN = new Set(['committed', 'rolled-back', 'deferred']);

function falseAcks(world: World): Violation[] {
  return world.deliveries
    .filter(({ settled, written }) => WRITTEN.has(settled ?? '') && !written)
    .map(({ page, uuid }) => ({
      symptom: 'S7:settlement acknowledged, nothing written',
      detail: `${page} ${uuid}`,
    }));
}

function sentAgain(world: World): Violation[] {
  const { queue } = world.storage.database(getOrCreateCacheScope());
  const answered = (delivery: (typeof world.deliveries)[number]) =>
    delivery.settled !== 'deferred' && !exempt(pageOf(world, delivery.page));
  const queued = world.deliveries
    .filter((delivery) => queue.has(delivery.uuid) && answered(delivery))
    .map(({ page, uuid, settled }) => ({
      symptom: `S8:answered head still queued (${settled ?? 'unsettled'})`,
      detail: `${page} ${uuid}`,
    }));
  // Settled or not, a head is not sent once more after an answer was kept.
  const twice = world.deliveries
    .filter(
      (delivery, index) =>
        answered(delivery) &&
        world.deliveries
          .slice(index + 1)
          .some(({ uuid }) => uuid === delivery.uuid)
    )
    .map(({ page, uuid, settled }) => ({
      symptom: `S8:answered head sent again (${settled ?? 'unsettled'})`,
      detail: `${page} ${uuid}`,
    }));
  return [...queued, ...twice];
}

function olderOpens(world: World): Violation[] {
  const violations: Violation[] = [];
  const newest = new Map<string, number>();
  for (const { scope, buildTime, engine } of world.storage.opens) {
    const before = newest.get(scope) ?? buildTime;
    if (buildTime < before)
      violations.push({
        symptom: 'S4:older build opened after newer',
        detail: engine,
      });
    newest.set(scope, Math.max(before, buildTime));
  }
  return violations;
}

function uncodedRefusals(world: World): Violation[] {
  return world.calls
    .filter(
      ({ result, moot, error }) =>
        result === 'error' &&
        !moot &&
        typeof (error as { errorCode?: unknown }).errorCode !== 'string' &&
        (error as Error).name !== 'CacheNavigationError'
    )
    .map(({ page, kind, error }) => ({
      symptom: `S5:${kind} refused without a code: ${errorClass(error)}`,
      detail: page,
    }));
}

function cachesNotBack(world: World, live: Page[]): Violation[] {
  const violations: Violation[] = [];
  for (const page of live) {
    if (world.reloadRequests.includes(page.id)) continue;
    const probes = world.calls.filter(
      (call) => call.page === page.id && call.probe === true
    );
    const back =
      page.host !== undefined &&
      !page.host.disabled &&
      !page.cacheOff &&
      page.recovery.state() === 'ready' &&
      probes.length > 0 &&
      probes.every(({ result }) => result === 'ok');
    if (back || (page.host?.paused && heldByFrozen(world))) continue;
    violations.push({
      symptom: `L1:cache not back (${cacheState(page, probes)})`,
      detail: page.id,
    });
  }
  return violations;
}

function missingEngine(world: World, pages: Page[]): Violation[] {
  const live = pages.filter(({ id }) => !world.reloadRequests.includes(id));
  if (live.length === 0) return [];
  const newest = Math.max(...live.map((page) => page.context.buildTime));
  const scope = getOrCreateCacheScope();
  const state = [...world.coordinators.values()]
    .filter(({ buildTime }) => buildTime === newest)
    .findLast((coordinator) => coordinator.scope() === scope)
    ?.coreState();
  if (state?.startsWith('active')) return [];
  // Each attempt to take it over waits, then fails. One whose assets do not
  // load never gets to wait.
  const loads = !world.injected.some((fault) => /assets$/.test(fault));
  const waits =
    state?.startsWith('resetting-after-loss') ||
    (state?.startsWith('activating') && loads);
  if (waits && heldByFrozen(world)) return [];
  return [
    {
      symptom: `L2:no active engine (${state?.replace(/[@:/].*/, '') ?? 'no coordinator'})`,
      detail: state ?? '',
    },
  ];
}

function unsettledCalls(world: World): Violation[] {
  return world.calls
    .filter(
      ({ page, result }) => result === undefined && !exempt(pageOf(world, page))
    )
    .map(({ page, kind, issuedAt }) => ({
      symptom: `L3:${kind} never settled`,
      detail: `${page} since ${issuedAt}`,
    }));
}

/** The longest a page waits, in its own visible time, for a read: for the
 * handshake, then for the answer, whose deadline an owner change may start
 * again once. */
const READ_WAIT_MS = 3 * DEFAULT_REQUEST_TIMEOUT_MS;
/** The longest a page waits, in its own visible time, for a draft: in the
 * page for the handshake, then queued at the coordinator, and a little for
 * the engine. */
const DRAFT_WAIT_MS = 2 * QUEUED_WRITE_TIMEOUT_MS + 5_000;

function longWaits(world: World): Violation[] {
  return world.calls.flatMap(({ page, kind, issuedAt, settledAt, probe }) => {
    if (kind === 'send' || probe) return [];
    const asked = pageOf(world, page);
    if (!asked || exempt(asked) || !asked.context.alive) return [];
    const waited = asked.visibleMs(issuedAt, settledAt ?? world.sim.now);
    if (waited <= (kind === 'read' ? READ_WAIT_MS : DRAFT_WAIT_MS)) return [];
    return [
      {
        symptom: `L4:${kind} waited too long${settledAt === undefined ? ', unsettled' : ''}`,
        detail: `${page} since ${issuedAt}: ${waited} ms visible`,
      },
    ];
  });
}

export function check(world: World): Violation[] {
  const live = world.livePages().filter((page) => !exempt(page));
  return [
    ...world.storage.openConflicts.map((detail) => ({
      symptom: 'S1:two engines open',
      detail,
    })),
    ...retirements(world),
    ...needlessReloads(world),
    ...lostWrites(world),
    ...untold(world),
    ...needlesslyTold(world),
    ...needlessWipes(world),
    ...olderOpens(world),
    ...falseAcks(world),
    ...sentAgain(world),
    ...uncodedRefusals(world),
    ...world.sim.uncaught.map((error) => ({
      symptom: `S6:uncaught ${errorClass(error)}`,
      detail: String(error),
    })),
    ...cachesNotBack(world, live),
    ...missingEngine(world, live),
    ...unsettledCalls(world),
    ...longWaits(world),
  ];
}

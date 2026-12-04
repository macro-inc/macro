import { afterEach, describe, expect, it, vi } from 'vitest';
import { INITIAL_CACHE_REVISION } from '../protocol';
import {
  SETTLEMENT_WAIT_LIMIT_MS,
  SETTLEMENT_WAIT_MS,
} from './coordinator-core';
import {
  CACHE_COORDINATOR_PROTOCOL_VERSION,
  coordinatorLivenessLockName,
  databaseOwnerLockName,
  type EngineOpenOutcome,
} from './coordinator-protocol';
import {
  type CoordinatorMessagePort,
  CoordinatorRouter,
  HIDDEN_OWNER_IDLE_MS,
  keepsHiddenOwners,
  queryHeldLockNames,
} from './coordinator-router';
import type { CacheTakeoverMessage } from './coordinator-takeover';
import { HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS } from './startup';

class FakePort extends EventTarget {
  readonly messages: unknown[] = [];
  readonly received: unknown[] = [];
  readonly events: string[] = [];
  closed = false;
  started = false;
  onmessage: ((event: MessageEvent<unknown>) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  effectProtocol = false;
  readonly throwKinds = new Set<string>();

  postMessage(message: unknown): void {
    const payload = effectPayload(message);
    const kind = String((payload as { kind?: unknown })?.kind ?? 'unknown');
    if (this.throwKinds.has(kind)) throw new Error(`${kind} send failed`);
    this.messages.push(message);
    this.events.push(`post:${kind}`);
  }

  close(): void {
    this.closed = true;
    this.events.push('close');
  }

  start(): void {
    this.started = true;
    if (this.effectProtocol) this.effectReady();
  }

  receive(message: unknown): void {
    this.received.push(message);
    if (this.effectProtocol) {
      this.dispatchEvent(new MessageEvent('message', { data: [1, message] }));
      return;
    }
    this.onmessage?.({ data: message, ports: [] } as unknown as MessageEvent);
  }

  effectReady(): void {
    this.dispatchEvent(new MessageEvent('message', { data: [0] }));
  }
}

const effectPayload = (message: unknown): unknown =>
  Array.isArray(message) && message[0] === 0 ? message[1] : message;

const version = {
  coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
} as const;

const register = async (
  router: CoordinatorRouter,
  port: FakePort,
  tabId: string,
  buildTime = 0,
  generation?: number
): Promise<void> => {
  await router.handleTabMessage(port as CoordinatorMessagePort, {
    ...version,
    kind: 'register-tab',
    scope: 'scope',
    tabId,
    livenessLockName: `graphql-cache-tab:scope:${tabId}`,
    visible: true,
    buildTime,
    ...(generation === undefined ? {} : { generation }),
  });
};

const attach = async (
  router: CoordinatorRouter,
  tabPort: FakePort,
  tabId: string,
  ownerEpoch: number,
  enginePort: FakePort
): Promise<void> => {
  enginePort.effectProtocol = true;
  await router.handleTabMessage(tabPort as CoordinatorMessagePort, {
    ...version,
    kind: 'attach-engine-port',
    tabId,
    ownerEpoch,
    enginePort: enginePort as unknown as MessagePort,
  });
};

const TEST_ENGINE_CLIENT_ID = 'engine-client';

const ready = (
  enginePort: FakePort,
  tabId: string,
  ownerEpoch: number,
  proof: 'opened-existing' | 'wiped-before-open',
  openOutcome: EngineOpenOutcome = proof === 'wiped-before-open'
    ? 'reset-storage-uncertain'
    : 'opened-existing'
): void => {
  const sent = (kind: string) =>
    enginePort.received.some(
      (message) => (message as { kind?: unknown }).kind === kind
    );
  if (!sent('engine-assets-ready')) {
    enginePort.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId,
      ownerEpoch,
    });
  }
  if (!sent('owner-lock-acquired')) {
    enginePort.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId,
      ownerEpoch,
    });
  }
  enginePort.receive({
    ...version,
    kind: 'engine-ready',
    tabId,
    ownerEpoch,
    ownerLockName: databaseOwnerLockName('scope'),
    ownerLockHeld: true,
    ownerLockClientId: TEST_ENGINE_CLIENT_ID,
    databaseActionProof: proof,
    openOutcome,
    queue: openOutcome === 'opened-existing' ? 'preserved' : 'reset',
  });
};

const messagesOfKind = <T extends string>(port: FakePort, kind: T) =>
  port.messages
    .map(effectPayload)
    .filter(
      (message): message is Record<string, unknown> & { kind: T } =>
        typeof message === 'object' &&
        message !== null &&
        (message as { kind?: unknown }).kind === kind
    );

/** Fails every later send of startup progress, as the coordinator's own ports
 * do when a send fails. */
const failStartupNews = (port: FakePort): void => {
  const post = port.postMessage.bind(port);
  port.postMessage = (message: unknown) => {
    const { kind } = effectPayload(message) as { kind?: unknown };
    if (kind === 'engine-startup') port.onmessageerror?.();
    else post(message);
  };
};

describe('CoordinatorRouter', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('reports recovery reset success only after ready proof and failure on activation failure', async () => {
    const observations: Array<Record<string, unknown>> = [];
    const setupRecovery = async () => {
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        watchTabLock: () => () => {},
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      const engineA = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, tabB, 'tab-b');
      await attach(router, tabA, 'tab-a', 1, engineA);
      ready(engineA, 'tab-a', 1, 'opened-existing');
      await router.handleTabMessage(tabA as CoordinatorMessagePort, {
        ...version,
        kind: 'engine-lost',
        tabId: 'tab-a',
        ownerEpoch: 1,
        reason: 'injected abrupt loss',
      });
      expect(router.snapshot()?.state).toMatchObject({
        kind: 'activating',
        ownerEpoch: 2,
        databaseAction: 'wipe-before-open',
      });
      expect(
        observations.filter(
          (observation) => observation.name === 'graphql_cache.reset_wipe'
        )
      ).toEqual([]);
      return { router, tabB };
    };

    const successful = await setupRecovery();
    const successfulEngine = new FakePort();
    await attach(
      successful.router,
      successful.tabB,
      'tab-b',
      2,
      successfulEngine
    );
    ready(successfulEngine, 'tab-b', 2, 'wiped-before-open');
    expect(
      observations.filter(
        (observation) => observation.name === 'graphql_cache.reset_wipe'
      )
    ).toEqual([
      expect.objectContaining({
        outcome: 'success',
        resetReason: 'abrupt-owner-loss',
      }),
    ]);

    observations.length = 0;
    const failed = await setupRecovery();
    const failedEngine = new FakePort();
    await attach(failed.router, failed.tabB, 'tab-b', 2, failedEngine);
    failedEngine.receive({
      ...version,
      kind: 'activation-failed',
      tabId: 'tab-b',
      ownerEpoch: 2,
      reason: 'OPFS recovery open failed',
      failureCode: 'recovery-open-failed',
    });
    expect(
      observations.filter(
        (observation) => observation.name === 'graphql_cache.reset_wipe'
      )
    ).toEqual([
      expect.objectContaining({
        outcome: 'error',
        resetReason: 'abrupt-owner-loss',
      }),
    ]);
  });

  it.each([
    { planned: true, blocked: false },
    { planned: false, blocked: false },
    { planned: true, blocked: true },
  ])(
    'records a reset completed by an immediately draining owner (planned: $planned, blocked: $blocked)',
    async ({ planned, blocked }) => {
      vi.useFakeTimers();
      const observations: Array<Record<string, unknown>> = [];
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        watchTabLock: () => () => undefined,
        telemetry: { record: (event) => observations.push(event), flush() {} },
        handoffReadTimeoutMs: 0,
        hideGraceMs: 0,
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      const engineA = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, tabB, 'tab-b');
      await attach(router, tabA, 'tab-a', 1, engineA);
      ready(engineA, 'tab-a', 1, 'opened-existing');
      await router.handleTabMessage(tabA, {
        ...version,
        kind: planned ? 'engine-lost' : 'navigation-departure',
        tabId: 'tab-a',
        ownerEpoch: 1,
        reason: 'old owner left',
      });
      const engineB = new FakePort();
      await attach(router, tabB, 'tab-b', 2, engineB);
      if (planned && !blocked)
        await router.handleTabMessage(tabA, {
          ...version,
          kind: 'tab-visibility',
          tabId: 'tab-a',
          visible: false,
        });
      await router.handleTabMessage(tabB, {
        ...version,
        kind: 'tab-visibility',
        tabId: 'tab-b',
        visible: false,
      });
      await router.handleTabMessage(tabB, {
        ...version,
        kind: 'cache-request',
        tabId: 'tab-b',
        request: { id: 99, kind: 'current-revision' },
      });
      await vi.advanceTimersByTimeAsync(0);
      const outcome = planned ? 'reset-storage-uncertain' : 'reset-corrupt';
      ready(engineB, 'tab-b', 2, 'wiped-before-open', outcome);
      expect(router.snapshot()?.state).toMatchObject({
        kind: 'draining',
        ownerEpoch: 2,
      });
      expect(messagesOfKind(engineB, 'engine-request')).toEqual([]);
      expect(messagesOfKind(tabB, 'engine-replaced')).toMatchObject([
        { ownerEpoch: 2, openOutcome: outcome },
      ]);
      // Hosts learn the reset, but must not resume reads against the draining owner.
      const resetIndex = tabB.events.lastIndexOf('post:engine-replaced');
      expect(tabB.events[resetIndex + 1]).toBe('post:cache-read-availability');
      expect(
        messagesOfKind(tabB, 'cache-read-availability').at(-1)
      ).toMatchObject({
        ownerEpoch: 2,
        state: blocked ? 'blocked' : 'waiting',
      });
      const reason = planned ? 'abrupt-owner-loss' : 'integrity-failure';
      for (const name of [
        'graphql_cache.storage_reset_required',
        'graphql_cache.logical_reset',
        'graphql_cache.reset_wipe',
      ]) {
        expect(
          observations.filter((event) => event.name === name)
        ).toMatchObject([{ resetReason: reason }]);
      }
      const wipes = observations.filter(
        (event) => event.name === 'graphql_cache.reset_wipe'
      );
      expect(wipes).toMatchObject([
        { outcome: 'success', openOutcome: outcome },
      ]);
      if (planned) {
        expect(wipes[0]).toHaveProperty('resetAttempt', 'wipe-before-open');
        // A later drain failure must not retroactively fail the completed reset.
        engineB.receive({
          ...version,
          kind: 'engine-fatal',
          tabId: 'tab-b',
          ownerEpoch: 2,
          reason: 'drain failed after ready',
          fatalCode: 'runtime-failure',
        });
        expect(
          observations.filter(
            (event) => event.name === 'graphql_cache.reset_wipe'
          )
        ).toEqual(wipes);
      } else {
        expect(wipes[0]).not.toHaveProperty('resetAttempt');
        engineB.receive({
          ...version,
          kind: 'engine-drained',
          tabId: 'tab-b',
          ownerEpoch: 2,
        });
        expect(router.snapshot()?.state.kind).toBe('parked');
        await router.handleTabMessage(tabB, {
          ...version,
          kind: 'tab-visibility',
          tabId: 'tab-b',
          visible: true,
        });
        const engineC = new FakePort();
        await attach(router, tabB, 'tab-b', 3, engineC);
        ready(engineC, 'tab-b', 3, 'opened-existing');
        expect(messagesOfKind(tabB, 'engine-replaced')).toMatchObject([
          { ownerEpoch: 2, openOutcome: 'reset-corrupt' },
          { ownerEpoch: 3, openOutcome: 'opened-existing' },
        ]);
        expect(messagesOfKind(engineC, 'engine-request')).toHaveLength(1);
        expect(
          observations.filter(
            (event) => event.name === 'graphql_cache.reset_wipe'
          )
        ).toEqual(wipes);
      }
    }
  );

  it('backs off repeated recovery attempts without end, telling tabs to run uncached meanwhile', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const initialEngine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, initialEngine);

    initialEngine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    initialEngine.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    initialEngine.receive({
      ...version,
      kind: 'activation-failed',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'initial OPFS open failed',
      failureCode: 'initialization-failed',
    });
    await vi.advanceTimersByTimeAsync(0);

    const backoffDelays = [100, 200, 400, 800, 1_600];
    const recover = async (attempt: number, outcome: 'fail' | 'open') => {
      const state = router.snapshot()?.state;
      expect(state).toMatchObject({
        kind: 'activating',
        ownerEpoch: attempt + 1,
        databaseAction: 'wipe-before-open',
      });
      if (state?.kind !== 'activating') {
        throw new Error('expected an activating recovery owner');
      }
      const tabId = state.tabId;
      const tab = tabId === 'tab-a' ? tabA : tabB;
      const engine = new FakePort();
      await attach(router, tab, tabId, state.ownerEpoch, engine);
      engine.receive({
        ...version,
        kind: 'engine-assets-ready',
        tabId,
        ownerEpoch: state.ownerEpoch,
      });
      engine.receive({
        ...version,
        kind: 'owner-lock-acquired',
        tabId,
        ownerEpoch: state.ownerEpoch,
      });
      if (outcome === 'open') {
        ready(engine, tabId, state.ownerEpoch, 'wiped-before-open');
        return;
      }
      engine.receive({
        ...version,
        kind: 'activation-failed',
        tabId,
        ownerEpoch: state.ownerEpoch,
        reason: 'OPFS path remove failed (NoModificationAllowedError)',
        failureCode: 'recovery-open-failed',
      });
      expect(router.snapshot()?.state).toMatchObject({
        kind: 'resetting-after-loss',
        nextEpoch: attempt + 2,
      });
      const delay = backoffDelays[attempt - 1] ?? 30_000;
      await vi.advanceTimersByTimeAsync(
        Math.min(delay, 100 * 2 ** (attempt - 1)) - 1
      );
      expect(router.snapshot()?.state.kind).toBe('resetting-after-loss');
      await vi.advanceTimersByTimeAsync(1);
    };

    for (let attempt = 1; attempt <= 4; attempt += 1) {
      await recover(attempt, 'fail');
      for (const tab of [tabA, tabB])
        expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([]);
    }
    for (let attempt = 5; attempt <= 20; attempt += 1) {
      await recover(attempt, 'fail');
      for (const tab of [tabA, tabB])
        expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([
          expect.objectContaining({
            reason: expect.stringContaining(
              'OPFS path remove failed (NoModificationAllowedError)'
            ),
            unavailableReason: 'recovery-failed',
          }),
        ]);
    }

    await recover(21, 'open');

    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      ownerEpoch: 22,
    });
    // The outage is over: a page that comes now hears of none.
    const late = new FakePort();
    await register(router, late, 'tab-late');
    expect(messagesOfKind(late, 'cache-unavailable')).toEqual([]);
  });

  it.each([
    { served: 'a request', heartbeats: 1, backsOff: false },
    { served: 'nothing yet', heartbeats: 1, backsOff: true },
    { served: 'nothing for thirty seconds', heartbeats: 15, backsOff: false },
  ])(
    'backs off from engines that open and fail, until one serves: $served',
    async ({ served, heartbeats, backsOff }) => {
      vi.useFakeTimers();
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        watchTabLock: () => () => {},
      });
      const tab = new FakePort();
      await register(router, tab, 'tab-a');
      const open = async (ownerEpoch: number) => {
        const engine = new FakePort();
        await attach(router, tab, 'tab-a', ownerEpoch, engine);
        ready(engine, 'tab-a', ownerEpoch, 'opened-existing');
        expect(router.snapshot()?.state.kind).toBe('active');
        return engine;
      };
      const fail = (engine: FakePort, ownerEpoch: number) =>
        engine.receive({
          ...version,
          kind: 'engine-fatal',
          tabId: 'tab-a',
          ownerEpoch,
          reason: 'first request failed',
        });

      for (let epoch = 1; epoch <= 5; epoch += 1) {
        fail(await open(epoch), epoch);
        await vi.advanceTimersByTimeAsync(epoch === 1 ? 0 : 100 * 2 ** epoch);
      }
      expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([]);
      fail(await open(6), 6);
      expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([
        expect.objectContaining({ unavailableReason: 'recovery-failed' }),
      ]);
      await vi.advanceTimersByTimeAsync(1_599);
      expect(router.snapshot()?.state.kind).toBe('resetting-after-loss');
      await vi.advanceTimersByTimeAsync(1);

      const engine = await open(7);
      const ask = async (id: number, kind: 'init' | 'clear') => {
        await router.handleTabMessage(tab as CoordinatorMessagePort, {
          ...version,
          kind: 'cache-request',
          tabId: 'tab-a',
          request:
            kind === 'init' ? { id, kind, scope: 'scope' } : { id, kind },
        });
        const route = messagesOfKind(engine, 'engine-request').at(
          -1
        ) as unknown as { routeId: number };
        engine.receive({
          ...version,
          kind: 'engine-response',
          ownerEpoch: 7,
          routeId: route.routeId,
          response: { id: route.routeId, ok: true, result: null },
        });
      };
      await ask(1, 'init');
      if (served === 'a request') await ask(2, 'clear');
      for (let beat = 1; beat <= heartbeats; beat += 1) {
        await vi.advanceTimersByTimeAsync(2_000);
        engine.receive({
          ...version,
          kind: 'heartbeat-ack',
          ownerEpoch: 7,
          heartbeatId: messagesOfKind(engine, 'heartbeat').at(-1)?.heartbeatId,
        });
      }
      fail(engine, 7);
      // The first loss of an engine that served is replaced at once again.
      await vi.advanceTimersByTimeAsync(0);
      if (backsOff) {
        expect(router.snapshot()?.state.kind).toBe('resetting-after-loss');
        await vi.advanceTimersByTimeAsync(3_200);
      }
      expect(router.snapshot()?.state).toMatchObject({
        kind: 'activating',
        ownerEpoch: 8,
      });
    }
  );

  it('registers only after independent liveness-lock contention succeeds', async () => {
    let releaseVerification: ((held: boolean) => void) | undefined;
    const verification = new Promise<boolean>((resolve) => {
      releaseVerification = resolve;
    });
    const router = new CoordinatorRouter({
      verifyTabLockHeld: () => verification,
      watchTabLock: () => () => {},
    });
    const port = new FakePort();

    const registration = register(router, port, 'tab-a');
    expect(port.messages).toEqual([]);
    expect(router.snapshot()).toBeUndefined();
    releaseVerification?.(true);
    await registration;

    expect(messagesOfKind(port, 'registered')).toHaveLength(1);
    expect(messagesOfKind(port, 'become-owner')).toContainEqual(
      expect.objectContaining({
        tabId: 'tab-a',
        ownerEpoch: 1,
        databaseAction: 'open-existing',
      })
    );
  });

  it('cancels an exact pending registration on MessagePort messageerror', async () => {
    let finishVerification!: (held: boolean) => void;
    const verification = new Promise<boolean>((resolve) => {
      finishVerification = resolve;
    });
    const router = new CoordinatorRouter({
      verifyTabLockHeld: () => verification,
      watchTabLock: () => () => {},
    });
    const stalePort = new FakePort();
    router.connect(stalePort as CoordinatorMessagePort);
    stalePort.receive({
      ...version,
      kind: 'register-tab',
      scope: 'scope',
      tabId: 'stale-tab',
      livenessLockName: 'graphql-cache-tab:scope:stale-tab',
      visible: true,
      buildTime: 0,
    });

    stalePort.onmessageerror?.();
    finishVerification(true);
    await vi.waitFor(() => expect(stalePort.closed).toBe(true));
    await Promise.resolve();

    expect(messagesOfKind(stalePort, 'registered')).toHaveLength(0);
    expect(messagesOfKind(stalePort, 'become-owner')).toHaveLength(0);
    expect(router.snapshot()).toBeUndefined();

    const livePort = new FakePort();
    await register(router, livePort, 'live-tab');
    expect(messagesOfKind(livePort, 'become-owner')).toContainEqual(
      expect.objectContaining({ tabId: 'live-tab', ownerEpoch: 1 })
    );
    expect(router.snapshot()?.tabIds).toEqual(['live-tab']);
  });

  it('rejects registration when the page does not already hold its lock', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => false,
      watchTabLock: () => () => {},
    });
    const port = new FakePort();

    await register(router, port, 'tab-a');

    expect(port.closed).toBe(true);
    expect(messagesOfKind(port, 'protocol-error')).toContainEqual(
      expect.objectContaining({
        error: 'tab registration requires an already-held liveness lock',
      })
    );
    expect(router.snapshot()).toBeUndefined();
  });

  it('reports an unknown message kind from a newer tab as a protocol error', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const port = new FakePort();
    await register(router, port, 'tab-a');
    const fromNewerTab = JSON.parse('"tab-took-a-nap"');

    await expect(
      router.handleTabMessage(port as CoordinatorMessagePort, {
        ...version,
        kind: fromNewerTab,
        tabId: 'tab-a',
      })
    ).resolves.toBeUndefined();

    expect(messagesOfKind(port, 'protocol-error')).toContainEqual(
      expect.objectContaining({
        error: 'invalid tab-took-a-nap coordinator envelope',
      })
    );
  });

  it('routes colliding tab ids through unique engine ids, restores responses, and fans pushes', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    const tabC = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    await register(router, tabC, 'tab-c');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    await router.handleTabMessage(tabB as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-b',
      request: { id: 4, kind: 'clear' },
    });
    await router.handleTabMessage(tabC as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-c',
      request: { id: 4, kind: 'clear' },
    });
    const routes = messagesOfKind(engine, 'engine-request');
    expect(routes).toHaveLength(2);
    const first = routes[0]!;
    expect(first.routeId).not.toBe(routes[1]?.routeId);
    expect((first.request as { id: number }).id).toBe(first.routeId);

    const second = routes[1] as unknown as { routeId: number };
    engine.receive({
      ...version,
      kind: 'engine-response',
      ownerEpoch: 1,
      routeId: second.routeId,
      response: { id: second.routeId, ok: true, result: 'tab-c' },
    });
    expect(messagesOfKind(tabC, 'cache-message')).toContainEqual(
      expect.objectContaining({
        message: { id: 4, ok: true, result: 'tab-c' },
      })
    );

    engine.receive({
      ...version,
      kind: 'engine-push',
      ownerEpoch: 1,
      push: {
        kind: 'cache-changed',
        revision: INITIAL_CACHE_REVISION,
      },
    });
    for (const tab of [tabA, tabB, tabC]) {
      expect(messagesOfKind(tab, 'cache-message')).toContainEqual(
        expect.objectContaining({
          message: {
            kind: 'cache-changed',
            revision: INITIAL_CACHE_REVISION,
          },
        })
      );
    }
  });

  it('orders drain after earlier routes and elects open-existing only after drained', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await router.handleTabMessage(tabB as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-b',
      request: { id: 1, kind: 'clear' },
    });
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'graceful-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });

    expect(
      engine.messages
        .map(effectPayload)
        .filter(
          (message) =>
            typeof message === 'object' && message !== null && 'kind' in message
        )
        .slice(-2)
        .map((message) => (message as { kind: string }).kind)
    ).toEqual(['engine-request', 'drain-engine']);
    expect(messagesOfKind(tabB, 'become-owner')).toHaveLength(0);
    const route = messagesOfKind(engine, 'engine-request')[0] as unknown as {
      routeId: number;
    };
    engine.receive({
      ...version,
      kind: 'engine-response',
      ownerEpoch: 1,
      routeId: route.routeId,
      response: { id: route.routeId, ok: true, result: null },
    });
    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });

    expect(messagesOfKind(tabB, 'become-owner')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 2,
        databaseAction: 'open-existing',
      })
    );
    expect(tabA.closed).toBe(true);
  });

  it('elects open-existing after an owner navigation departure', async () => {
    const observations: Array<Record<string, unknown>> = [];
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'navigation-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'pagehide',
    });

    expect(messagesOfKind(tabB, 'become-owner')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 2,
        databaseAction: 'open-existing',
      })
    );
    expect(messagesOfKind(tabA, 'terminate-engine')).toHaveLength(0);
    expect(tabA.closed).toBe(true);
    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.owner',
        outcome: 'graceful',
        ownerEvent: 'navigation-departure',
      })
    );
    expect(observations).not.toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.storage_reset_required',
      })
    );
  });

  it('retains wipe-before-open when a recovery owner navigates during activation', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'engine-lost',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'engine failed',
    });
    expect(messagesOfKind(tabB, 'become-owner')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 2,
        databaseAction: 'wipe-before-open',
      })
    );

    await router.handleTabMessage(tabB as CoordinatorMessagePort, {
      ...version,
      kind: 'navigation-departure',
      tabId: 'tab-b',
      ownerEpoch: 2,
      reason: 'pagehide during recovery',
    });

    expect(messagesOfKind(tabA, 'become-owner')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 3,
        databaseAction: 'wipe-before-open',
      })
    );
  });

  it('counts an unknown response with the current direct-route tuple as stale', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    await register(router, tabA, 'tab-a');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    engine.receive({
      ...version,
      kind: 'engine-response',
      ownerEpoch: 1,
      routeId: 999,
      response: { id: 999, ok: true, result: 'stale' },
    });

    expect(router.snapshot()?.staleMessageDrops).toBe(1);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      ownerEpoch: 1,
    });
    expect(messagesOfKind(tabA, 'terminate-engine')).toHaveLength(0);
  });

  it('closes the engine port and fails its owner when transport construction throws', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    await register(router, tabA, 'tab-a');
    const engine = new FakePort();
    const addEventListener = engine.addEventListener.bind(engine);
    vi.spyOn(engine, 'addEventListener').mockImplementation(
      (type, listener, options) => {
        if (type === 'messageerror') {
          throw new Error('listener setup failed');
        }
        addEventListener(type, listener, options);
      }
    );

    await expect(attach(router, tabA, 'tab-a', 1, engine)).resolves.toBe(
      undefined
    );

    expect(engine.closed).toBe(true);
    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: expect.stringContaining('listener setup failed'),
      })
    );
  });

  it('fails its owner instead of propagating an engine request send failure', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    engine.throwKinds.add('engine-request');

    await expect(
      router.handleTabMessage(tabB as CoordinatorMessagePort, {
        ...version,
        kind: 'cache-request',
        tabId: 'tab-b',
        request: { id: 20, kind: 'clear' },
      })
    ).resolves.toBeUndefined();

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: expect.stringContaining('engine-request send failed'),
      })
    );
  });

  const heldLocks = (names: () => string[]) => async (): Promise<string[]> =>
    names();

  const livenessLocks = (...tabIds: string[]) =>
    tabIds.map((tabId) => `graphql-cache-tab:scope:${tabId}`);

  const busy = (engine: FakePort): void => {
    engine.receive({
      ...version,
      kind: 'owner-lock-busy',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
  };

  const fakeTakeoverChannel = () => {
    const posted: CacheTakeoverMessage[] = [];
    let deliver: ((message: CacheTakeoverMessage) => void) | undefined;
    return {
      posted,
      open: (
        _scope: string,
        onMessage: (message: CacheTakeoverMessage) => void
      ) => {
        deliver = onMessage;
        return {
          post: (message: CacheTakeoverMessage) => posted.push(message),
          close: () => {},
        };
      },
      deliver: (message: CacheTakeoverMessage) => deliver?.(message),
    };
  };

  /** Two tabs of this build queue work while another build's tab is alive
   * and the engine finds the owner lock busy. */
  const askForAnotherBuildsDatabase = async (
    { takeoverChannel }: { takeoverChannel: boolean } = {
      takeoverChannel: true,
    }
  ) => {
    const observations: Array<{ name: string; ownerEvent?: string }> = [];
    const channel = fakeTakeoverChannel();
    const router = new CoordinatorRouter({
      takeoverReplyTimeoutMs: 100,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      queryHeldLockNames: heldLocks(() =>
        livenessLocks('tab-a', 'tab-b', 'other-build-tab')
      ),
      openTakeoverChannel: takeoverChannel ? channel.open : () => undefined,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a', 2_000);
    await register(router, tabB, 'tab-b', 1_900);
    for (const [tab, tabId, request] of [
      [tabA, 'tab-a', { id: 1, kind: 'init', scope: 'scope' }],
      [tabB, 'tab-b', { id: 2, kind: 'clear' }],
    ] as const) {
      await router.handleTabMessage(tab as CoordinatorMessagePort, {
        ...version,
        kind: 'cache-request',
        tabId,
        request,
      });
    }
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    busy(engine);
    await vi.advanceTimersByTimeAsync(0);
    return { router, channel, observations, tabA, tabB, engine };
  };

  const expectUncached = (
    tabA: FakePort,
    tabB: FakePort,
    reason: string,
    unavailableReason: string
  ): void => {
    expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
      expect.objectContaining({
        ownerEpoch: 1,
        reason: expect.stringContaining(reason),
      }),
    ]);
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([
        expect.objectContaining({ unavailableReason }),
      ]);
    }
    // The handshake waits for an engine, which then serves the page.
    expect(messagesOfKind(tabA, 'cache-message')).toEqual([]);
    expect(messagesOfKind(tabB, 'cache-message')).toEqual([
      expect.objectContaining({
        message: expect.objectContaining({
          id: 2,
          ok: false,
          errorCode: 'owner-lock-unavailable',
        }),
      }),
    ]);
    // A page stops using the cache on the first of the two, and only this one
    // says why.
    const kinds = tabB.messages.map(
      (message) => (effectPayload(message) as { kind?: unknown }).kind
    );
    expect(kinds.indexOf('cache-unavailable')).toBeLessThan(
      kinds.indexOf('cache-message')
    );
  };

  it('asks another build for its database and keeps asking while nobody answers', async () => {
    vi.useFakeTimers();
    const { channel, observations, tabA, tabB, engine } =
      await askForAnotherBuildsDatabase();
    const elected = () =>
      [tabA, tabB].flatMap((tab) => messagesOfKind(tab, 'become-owner'));

    // The request carries the newest build among this coordinator's tabs.
    expect(channel.posted).toEqual([
      {
        takeover: 1,
        kind: 'request',
        scope: 'scope',
        requestId: expect.stringMatching(/^1:/),
        buildTime: 2_000,
      },
    ]);
    busy(engine);
    await vi.advanceTimersByTimeAsync(99);
    expect(channel.posted).toHaveLength(1);
    expect(messagesOfKind(tabB, 'cache-unavailable')).toHaveLength(0);

    // The holder may be between owners and unable to answer yet: the same
    // request goes out again while the engine keeps retrying the lock.
    await vi.advanceTimersByTimeAsync(1);
    expect(channel.posted).toHaveLength(2);
    expect(channel.posted[1]).toEqual(channel.posted[0]);
    expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([]);
    await vi.advanceTimersByTimeAsync(300);
    expect(channel.posted).toHaveLength(5);

    // Builds from before handover never answer; the engine's own lock budget
    // ends the attempt.
    engine.receive({
      ...version,
      kind: 'owner-lock-unavailable',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    expectUncached(
      tabA,
      tabB,
      'the engine stopped retrying',
      'owner-lock-timeout'
    );
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'owner-lock-unavailable'
      )
    ).toEqual([
      expect.objectContaining({
        errorCode: 'lock',
        unavailableReason: 'owner-lock-timeout',
      }),
    ]);

    // The tabs run uncached while the open is tried again.
    await vi.advanceTimersByTimeAsync(0);
    expect(elected()).toHaveLength(2);
    expect(elected().at(-1)).toMatchObject({
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
  });

  it('keeps waiting when the unknown lock was a tab of this build still registering', async () => {
    vi.useFakeTimers();
    const channel = fakeTakeoverChannel();
    const router = new CoordinatorRouter({
      takeoverReplyTimeoutMs: 100,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      // tab-late holds its liveness lock before it sends register-tab.
      queryHeldLockNames: heldLocks(() => livenessLocks('tab-a', 'tab-late')),
      openTakeoverChannel: channel.open,
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a', 2_000);
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    busy(engine);
    await vi.advanceTimersByTimeAsync(0);
    expect(channel.posted).toHaveLength(1);

    await register(router, new FakePort(), 'tab-late', 2_000);
    await vi.advanceTimersByTimeAsync(100);

    expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([]);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      phase: 'awaiting-owner-lock',
    });
    // Later busy reports find only this build's tabs and ask nobody.
    busy(engine);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(channel.posted).toHaveLength(1);
    expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([]);
  });

  it('runs uncached and tries on when a build that is not newer keeps its database', async () => {
    vi.useFakeTimers();
    const { router, channel, tabA, tabB } = await askForAnotherBuildsDatabase();
    const [request] = channel.posted;
    if (request?.kind !== 'request') throw new Error('missing request');

    channel.deliver({
      takeover: 1,
      kind: 'reply',
      scope: 'scope',
      requestId: request.requestId,
      decision: 'keep',
      buildTime: 2_000,
    });

    expectUncached(
      tabA,
      tabB,
      'another build keeps the database',
      'holder-kept'
    );
    expect(router.snapshot()?.state.kind).toBe('resetting-after-loss');
    for (const tab of [tabA, tabB])
      expect(messagesOfKind(tab, 'cache-superseded')).toEqual([]);
    await vi.advanceTimersByTimeAsync(100);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
  });

  it.each([
    ['a newer build', { buildTime: 3_000 }],
    ['a build that does not say how old it is', {}],
  ])('sends every tab on when %s keeps its database', async (_, reply) => {
    vi.useFakeTimers();
    const { router, channel, tabA, tabB } = await askForAnotherBuildsDatabase();
    const [request] = channel.posted;
    if (request?.kind !== 'request') throw new Error('missing request');

    channel.deliver({
      takeover: 1,
      kind: 'reply',
      scope: 'scope',
      requestId: request.requestId,
      decision: 'keep',
      ...reply,
    });

    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-superseded')).toHaveLength(1);
      expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([]);
    }
    expect(messagesOfKind(tabA, 'terminate-engine')).not.toEqual([]);
    // Nothing of this build opens the database again.
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(messagesOfKind(tabA, 'become-owner')).toHaveLength(1);
    expect(messagesOfKind(tabB, 'become-owner')).toEqual([]);
    expect(router.snapshot()?.state.kind).toBe('waiting-for-tab');
  });

  it('runs uncached, saying why, when it cannot ask the other build', async () => {
    vi.useFakeTimers();
    const { observations, tabA, tabB } = await askForAnotherBuildsDatabase({
      takeoverChannel: false,
    });

    expectUncached(
      tabA,
      tabB,
      'another build has live tabs',
      'no-takeover-channel'
    );
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'owner-lock-unavailable'
      )
    ).toEqual([
      expect.objectContaining({ unavailableReason: 'no-takeover-channel' }),
    ]);
  });

  it('keeps retrying the lock while the holding build hands it over', async () => {
    vi.useFakeTimers();
    const { router, channel, observations, tabA, tabB, engine } =
      await askForAnotherBuildsDatabase();
    const [request] = channel.posted;
    if (request?.kind !== 'request') throw new Error('missing request');

    // A reply to some other request changes nothing.
    channel.deliver({
      takeover: 1,
      kind: 'reply',
      scope: 'scope',
      requestId: 'another-request',
      decision: 'keep',
    });
    channel.deliver({
      takeover: 1,
      kind: 'reply',
      scope: 'scope',
      requestId: request.requestId,
      decision: 'yield',
    });
    for (let attempt = 2; attempt <= 4; attempt += 1) busy(engine);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(messagesOfKind(tabB, 'cache-unavailable')).toHaveLength(0);
    expect(channel.posted).toHaveLength(1);
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'takeover-granted'
      )
    ).toHaveLength(1);

    ready(engine, 'tab-a', 1, 'opened-existing');
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      tabId: 'tab-a',
    });
    expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([]);
  });

  it('asks for nothing once the engine took the lock during the lock query', async () => {
    vi.useFakeTimers();
    const channel = fakeTakeoverChannel();
    let answerQuery: ((names: string[]) => void) | undefined;
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      queryHeldLockNames: () =>
        new Promise<string[]>((resolve) => {
          answerQuery = resolve;
        }),
      openTakeoverChannel: channel.open,
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a', 2_000);
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });

    busy(engine);
    engine.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    answerQuery?.(livenessLocks('tab-a', 'other-build-tab'));
    await vi.advanceTimersByTimeAsync(5_000);

    expect(channel.posted).toEqual([]);
    expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([]);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      phase: 'opening-database',
    });
  });

  it("never takes a departed owner's lingering liveness lock for another build", async () => {
    vi.useFakeTimers();
    const channel = fakeTakeoverChannel();
    const router = new CoordinatorRouter({
      takeoverReplyTimeoutMs: 100,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      // The departed page's lock is still held while its document unloads.
      queryHeldLockNames: heldLocks(() => livenessLocks('tab-a', 'tab-b')),
      openTakeoverChannel: channel.open,
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a', 1_000);
    await register(router, tabB, 'tab-b', 1_000);
    const first = new FakePort();
    await attach(router, tabA, 'tab-a', 1, first);
    ready(first, 'tab-a', 1, 'opened-existing');
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'navigation-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'page navigation',
    });
    const next = new FakePort();
    await attach(router, tabB, 'tab-b', 2, next);
    next.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-b',
      ownerEpoch: 2,
    });

    // The departing engine still holds the lock for a moment.
    next.receive({
      ...version,
      kind: 'owner-lock-busy',
      tabId: 'tab-b',
      ownerEpoch: 2,
    });
    await vi.advanceTimersByTimeAsync(5_000);

    expect(channel.posted).toEqual([]);
    expect(messagesOfKind(tabB, 'cache-unavailable')).toEqual([]);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      tabId: 'tab-b',
      phase: 'awaiting-owner-lock',
    });
  });

  it('answers a ping, so a page can tell a lost connection from a slow engine', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');

    await router.handleTabMessage(tab as CoordinatorMessagePort, {
      ...version,
      kind: 'ping',
      tabId: 'tab-a',
    });

    expect(messagesOfKind(tab, 'pong')).toHaveLength(1);
  });

  /** An active engine of an older build, plus a second tab of that build. */
  const holdTheDatabase = async (buildTime: number) => {
    vi.useFakeTimers();
    const observations: Array<{ name: string; ownerEvent?: string }> = [];
    const channel = fakeTakeoverChannel();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      openTakeoverChannel: channel.open,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a', buildTime);
    await register(router, tabB, 'tab-b', buildTime);
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    const ask = (requestBuildTime: number) =>
      channel.deliver({
        takeover: 1,
        kind: 'request',
        scope: 'scope',
        requestId: 'request-1',
        buildTime: requestBuildTime,
      });
    return { router, channel, observations, tabA, tabB, engine, ask };
  };

  it('keeps its database for a build that is not newer', async () => {
    const { router, channel, tabA, tabB, engine, ask } =
      await holdTheDatabase(2_000);

    ask(2_000);
    ask(1_000);

    expect(channel.posted).toEqual([
      expect.objectContaining({ kind: 'reply', decision: 'keep' }),
      expect.objectContaining({ kind: 'reply', decision: 'keep' }),
    ]);
    expect(router.snapshot()?.state.kind).toBe('active');
    expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-superseded')).toEqual([]);
    }
  });

  it('hands its database to a newer build and sends every tab there', async () => {
    const { router, channel, observations, tabA, tabB, engine, ask } =
      await holdTheDatabase(1_000);

    ask(2_000);

    expect(channel.posted).toEqual([
      {
        takeover: 1,
        kind: 'reply',
        scope: 'scope',
        requestId: 'request-1',
        decision: 'yield',
        buildTime: 1_000,
      },
    ]);
    // The engine settles what it was given before any tab moves on.
    expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-superseded')).toEqual([]);
    }
    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-superseded')).toHaveLength(1);
    }
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'superseded'
      )
    ).toHaveLength(1);
    // Superseded tabs are refused quietly while they wait to reload.
    await router.handleTabMessage(tabB as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-b',
      request: { id: 5, kind: 'clear' },
    });
    expect(messagesOfKind(tabB, 'cache-message')).toEqual([
      expect.objectContaining({
        message: expect.objectContaining({
          id: 5,
          ok: false,
          errorCode: 'cache-superseded',
        }),
      }),
    ]);

    expect(router.snapshot()?.state.kind).toBe('waiting-for-tab');
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'abrupt-loss'
      )
    ).toEqual([]);

    // Nothing is elected again. A late tab of this build is sent on too, and a
    // second request finds nothing left to hand over.
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    const tabC = new FakePort();
    await register(router, tabC, 'tab-c', 1_000);
    for (const tab of [tabA, tabB, tabC]) {
      expect(messagesOfKind(tab, 'become-owner')).toHaveLength(
        tab === tabA ? 1 : 0
      );
    }
    expect(messagesOfKind(tabC, 'cache-superseded')).toHaveLength(1);
    expect(messagesOfKind(tabC, 'cache-unavailable')).toEqual([]);
    ask(3_000);
    expect(channel.posted).toHaveLength(1);
  });

  it('keeps serving a head a tab claimed until it settles, or for at most the wait', async () => {
    const { router, observations, tabA, tabB, engine, ask } =
      await holdTheDatabase(1_000);
    const claim = async () => {
      await router.handleTabMessage(tabB as CoordinatorMessagePort, {
        ...version,
        kind: 'cache-request',
        tabId: 'tab-b',
        request: {
          id: 7,
          kind: 'claim-next-mutation',
          owner: 'exchange-live:tab-b',
          nowMs: 0,
          leaseExpiresAtMs: 300_000,
        },
      });
      const route = messagesOfKind(engine, 'engine-request').at(
        -1
      ) as unknown as { routeId: number };
      engine.receive({
        ...version,
        kind: 'engine-response',
        ownerEpoch: 1,
        routeId: route.routeId,
        response: {
          id: route.routeId,
          ok: true,
          result: { transactionId: '42' },
        },
      });
    };
    await claim();

    ask(2_000);
    expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
    expect(
      observations.filter(
        ({ ownerEvent }) => ownerEvent === 'settlement-wait-started'
      )
    ).toEqual([expect.objectContaining({ count: 1 })]);

    // Nobody settles it: the handover goes ahead when the wait runs out.
    await vi.advanceTimersByTimeAsync(SETTLEMENT_WAIT_MS - 1);
    expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    expect(
      observations.filter(
        ({ ownerEvent }) => ownerEvent === 'settlement-wait-ended'
      )
    ).toEqual([
      expect.objectContaining({
        outcome: 'abrupt',
        count: 1,
        durationMs: SETTLEMENT_WAIT_MS,
      }),
    ]);
    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    for (const tab of [tabA, tabB])
      expect(messagesOfKind(tab, 'cache-superseded')).toHaveLength(1);
  });

  describe('a hidden startup kept for a head out', () => {
    // a starts and closes; b and c are hidden, and b hands over a commit.
    const hiddenElection = async () => {
      vi.useFakeTimers();
      const observations: Array<{ ownerEvent?: string; outcome?: string }> = [];
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        watchTabLock: () => () => undefined,
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      const [a, b, c] = [new FakePort(), new FakePort(), new FakePort()];
      await register(router, a, 'a');
      await register(router, b, 'b');
      await register(router, c, 'c');
      for (const [port, tabId] of [
        [b, 'b'],
        [c, 'c'],
      ] as const)
        await router.handleTabMessage(port as CoordinatorMessagePort, {
          ...version,
          kind: 'tab-visibility',
          tabId,
          visible: false,
        });
      await router.handleTabMessage(
        b as CoordinatorMessagePort,
        {
          ...version,
          kind: 'cache-request',
          tabId: 'b',
          request: {
            id: 9,
            kind: 'commit-optimistic-write',
            transactionId: '1',
            leaseOwner: 'b',
            leaseGeneration: '1',
            query: 'mutation Saved { saved }',
            data: { saved: true },
          },
        } as never
      );
      await router.handleTabMessage(
        a as CoordinatorMessagePort,
        {
          ...version,
          kind: 'disconnect-tab',
          tabId: 'a',
          reason: 'closed',
        } as never
      );
      expect(router.snapshot()?.state).toMatchObject({
        kind: 'activating',
        tabId: 'b',
      });
      return { router, b, c, observations };
    };

    it('is given up for another tab once it loads too long', async () => {
      const { router, b, c } = await hiddenElection();
      await vi.advanceTimersByTimeAsync(
        HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS - 1
      );
      expect(messagesOfKind(b, 'terminate-engine')).toEqual([]);
      await vi.advanceTimersByTimeAsync(5_000);
      expect(messagesOfKind(b, 'terminate-engine')).toHaveLength(1);
      expect(messagesOfKind(c, 'become-owner')).toHaveLength(1);
      expect(router.snapshot()?.state).toMatchObject({ tabId: 'c' });
    });

    it('keeps the whole budget once its tab is shown', async () => {
      const { router, b } = await hiddenElection();
      await vi.advanceTimersByTimeAsync(5_000);
      await router.handleTabMessage(b as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId: 'b',
        visible: true,
      });
      await vi.advanceTimersByTimeAsync(HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS);
      expect(messagesOfKind(b, 'terminate-engine')).toEqual([]);
      expect(router.snapshot()?.state).toMatchObject({ tabId: 'b' });
    });

    it('records the startup a shown tab takes over by opening', async () => {
      const { router, b, observations } = await hiddenElection();
      const d = new FakePort();
      await register(router, d, 'd');
      expect(messagesOfKind(b, 'terminate-engine')).toHaveLength(1);
      expect(router.snapshot()?.state).toMatchObject({ tabId: 'd' });
      expect(observations).toContainEqual(
        expect.objectContaining({
          ownerEvent: 'replacement',
          outcome: 'graceful',
        })
      );
    });
  });

  it('gives a head claimed during the wait a wait of its own, and claims none late in it', async () => {
    const { router, tabB, engine, ask } = await holdTheDatabase(1_000);
    const claim = async (id: number) => {
      await router.handleTabMessage(tabB as CoordinatorMessagePort, {
        ...version,
        kind: 'cache-request',
        tabId: 'tab-b',
        request: {
          id,
          kind: 'enqueue-optimistic-mutation',
          uuid: `mutation-${id}`,
          query: 'mutation M { m }',
          data: { m: true },
          createdAtMs: 0,
          owner: 'exchange-live:tab-b',
          nowMs: 0,
          leaseExpiresAtMs: 300_000,
        },
      });
      return messagesOfKind(engine, 'engine-request').at(-1) as unknown as {
        routeId: number;
      };
    };
    const answer = (routeId: number, transactionId: string) =>
      engine.receive({
        ...version,
        kind: 'engine-response',
        ownerEpoch: 1,
        routeId,
        response: {
          id: routeId,
          ok: true,
          result: {
            initialClaim: { kind: 'claimed', mutation: { transactionId } },
          },
        },
      });
    // The first enqueue is still out when the newer build asks.
    const first = await claim(7);
    ask(2_000);
    await vi.advanceTimersByTimeAsync(60_000);
    answer(first.routeId, '42');
    // Another claim gets its own full wait.
    await vi.advanceTimersByTimeAsync(5_000);
    answer((await claim(8)).routeId, '43');
    // Past this point a head claimed now could not settle before the limit.
    await vi.advanceTimersByTimeAsync(
      SETTLEMENT_WAIT_LIMIT_MS - SETTLEMENT_WAIT_MS - 65_000
    );
    const routed = messagesOfKind(engine, 'engine-request').length;
    await claim(9);
    expect(messagesOfKind(engine, 'engine-request')).toHaveLength(routed);
    await vi.advanceTimersByTimeAsync(SETTLEMENT_WAIT_MS - 5_000 - 1);
    expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
  });

  it('answers a newer build while draining and hands over once drained', async () => {
    const { router, channel, observations, tabA, tabB, engine, ask } =
      await holdTheDatabase(1_000);
    // Hiding the owner tab starts a drain, and the request lands during it.
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'tab-a',
      visible: false,
    });
    await vi.waitFor(() =>
      expect(router.snapshot()?.state.kind).toBe('draining')
    );
    expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);

    ask(2_000);
    ask(2_000);

    expect(channel.posted).toEqual([
      {
        takeover: 1,
        kind: 'reply',
        scope: 'scope',
        requestId: 'request-1',
        decision: 'yield',
        buildTime: 1_000,
      },
    ]);
    // Tabs keep their cache until the engine has closed the files.
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-superseded')).toEqual([]);
    }

    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-superseded')).toHaveLength(1);
    }
    // Nothing is elected again, although a visible tab remains.
    expect(messagesOfKind(tabB, 'become-owner')).toEqual([]);
    expect(router.snapshot()?.state.kind).toBe('waiting-for-tab');
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'superseded'
      )
    ).toHaveLength(1);
  });

  it('sends the tabs of an idle older build to the newer one without answering', async () => {
    vi.useFakeTimers();
    const channel = fakeTakeoverChannel();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      openTakeoverChannel: channel.open,
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a', 1_000);
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    engine.receive({
      ...version,
      kind: 'owner-lock-unavailable',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    expect(router.snapshot()?.state.kind).toBe('resetting-after-loss');

    channel.deliver({
      takeover: 1,
      kind: 'request',
      scope: 'scope',
      requestId: 'request-1',
      buildTime: 2_000,
    });

    expect(channel.posted).toEqual([]);
    expect(messagesOfKind(tab, 'cache-superseded')).toHaveLength(1);
    // The attempt that was due does not come.
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(messagesOfKind(tab, 'become-owner')).toHaveLength(1);
  });

  it('retries a busy lock within one build until the engine gives up', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      queryHeldLockNames: heldLocks(() => livenessLocks('tab-a')),
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });

    busy(engine);
    await vi.advanceTimersByTimeAsync(0);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      phase: 'awaiting-owner-lock',
    });

    engine.receive({
      ...version,
      kind: 'owner-lock-unavailable',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    expect(messagesOfKind(tab, 'cache-unavailable')).toHaveLength(1);
    expect(messagesOfKind(tab, 'terminate-engine')).toEqual([
      expect.objectContaining({
        reason: expect.stringContaining('the engine stopped retrying'),
      }),
    ]);
  });

  it('tries again without a wipe when an open finds the files still busy', async () => {
    vi.useFakeTimers();
    const observations: Array<{ name: string; ownerEvent?: string }> = [];
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    await router.handleTabMessage(tabB as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-b',
      request: { id: 1, kind: 'clear' },
    });
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    for (const kind of [
      'engine-assets-ready',
      'owner-lock-acquired',
    ] as const) {
      engine.receive({ ...version, kind, tabId: 'tab-a', ownerEpoch: 1 });
    }

    // A predecessor, such as a reloading tab's worker, kept the files open.
    engine.receive({
      ...version,
      kind: 'activation-failed',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'OPFS sync handle open failed (NoModificationAllowedError)',
      failureCode: 'storage-busy',
    });

    expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
      expect.objectContaining({
        ownerEpoch: 1,
        reason: expect.stringContaining('files stayed busy'),
      }),
    ]);
    expect(messagesOfKind(tabB, 'cache-message')).toEqual([
      expect.objectContaining({
        message: expect.objectContaining({
          id: 1,
          ok: false,
          errorCode: 'owner-lock-unavailable',
        }),
      }),
    ]);
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([
        expect.objectContaining({
          reason: expect.stringContaining('files are still open'),
          unavailableReason: 'files-busy',
        }),
      ]);
    }
    expect(
      observations.filter(
        (observation) => observation.ownerEvent === 'storage-busy'
      )
    ).toEqual([
      expect.objectContaining({
        errorCode: 'opfs-io',
        unavailableReason: 'files-busy',
      }),
    ]);
    expect(
      observations.filter(
        (observation) =>
          observation.name === 'graphql_cache.reset_wipe' ||
          observation.name === 'graphql_cache.storage_reset_required'
      )
    ).toEqual([]);

    // The next attempt opens the existing database instead of wiping it, and a
    // tab that registers meanwhile does not wait for the backoff.
    const tabC = new FakePort();
    await register(router, tabC, 'tab-c');
    expect(messagesOfKind(tabC, 'cache-unavailable')).toHaveLength(1);
    const elected = () =>
      [tabA, tabB, tabC].flatMap((tab) => messagesOfKind(tab, 'become-owner'));
    expect(elected().at(-1)).toMatchObject({
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
    await vi.advanceTimersByTimeAsync(1_000);
    expect(elected()).toHaveLength(2);
  });

  it('lets the owner delete stale databases only when no other build has tabs', async () => {
    vi.useFakeTimers();
    let locks = livenessLocks('tab-a', 'old-build-tab');
    const setup = async () => {
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        watchTabLock: () => () => {},
        queryHeldLockNames: heldLocks(() => locks),
      });
      const tab = new FakePort();
      await register(router, tab, 'tab-a');
      const engine = new FakePort();
      await attach(router, tab, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      await vi.advanceTimersByTimeAsync(0);
      return tab;
    };

    expect(
      messagesOfKind(await setup(), 'remove-stale-databases')
    ).toHaveLength(0);

    locks = livenessLocks('tab-a');
    expect(messagesOfKind(await setup(), 'remove-stale-databases')).toEqual([
      {
        ...version,
        kind: 'remove-stale-databases',
        tabId: 'tab-a',
        ownerEpoch: 1,
      },
    ]);
  });

  it('replaces an engine that stops reporting while it tries the owner lock', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      ownerLockWaitTimeoutMs: 30,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });

    await vi.advanceTimersByTimeAsync(30);

    expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
      expect.objectContaining({
        reason: 'engine owner lock watchdog timed out',
      }),
    ]);
    // It never had the storage grant, so its replacement keeps the database.
    expect(messagesOfKind(tabB, 'become-owner')).toEqual([
      expect.objectContaining({
        ownerEpoch: 2,
        databaseAction: 'open-existing',
      }),
    ]);
  });

  it('allows slow asset loading and reports phase budgets to owners and late joiners', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      assetLoadTimeoutMs: 100,
      ownerLockWaitTimeoutMs: 30,
      activationTimeoutMs: 10,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    const engine = new FakePort();
    await register(router, tabA, 'tab-a');
    await attach(router, tabA, 'tab-a', 1, engine);
    await vi.advanceTimersByTimeAsync(50);
    expect(messagesOfKind(tabA, 'terminate-engine')).toHaveLength(0);
    expect(messagesOfKind(engine, 'open-engine')).toHaveLength(0);
    await register(router, tabB, 'tab-b');
    for (const tab of [tabA, tabB]) {
      expect(messagesOfKind(tab, 'engine-startup').at(-1)).toMatchObject({
        ownerEpoch: 1,
        phase: 'loading-assets',
        timeoutMs: 100,
      });
    }
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    // Loading assets grants no storage access; the lock wait comes first.
    expect(messagesOfKind(engine, 'open-engine')).toHaveLength(0);
    expect(messagesOfKind(tabB, 'engine-startup').at(-1)).toMatchObject({
      phase: 'awaiting-owner-lock',
      timeoutMs: 30,
    });
    engine.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    expect(messagesOfKind(engine, 'open-engine')).toHaveLength(1);
    expect(messagesOfKind(tabB, 'engine-startup').at(-1)).toMatchObject({
      phase: 'opening-database',
      timeoutMs: 10,
    });
    await vi.advanceTimersByTimeAsync(9);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await vi.advanceTimersByTimeAsync(50);
    expect(router.snapshot()?.state.kind).toBe('active');
    expect(messagesOfKind(tabA, 'terminate-engine')).toHaveLength(0);
  });

  it('retries failed bootstrap without storage resets and keeps the queued init', async () => {
    vi.useFakeTimers();
    const observations: Array<{ name: string }> = [];
    const router = new CoordinatorRouter({
      assetLoadTimeoutMs: 10,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
      telemetry: {
        record: (event) => observations.push(event),
        flush: vi.fn(),
      },
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    await router.handleTabMessage(tab as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-a',
      request: { kind: 'init', id: 9, scope: 'scope' },
    });
    await vi.advanceTimersByTimeAsync(11);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
    expect(router.snapshot()?.queuedRequestCount).toBe(1);
    expect(messagesOfKind(tab, 'cache-message')).toHaveLength(0);
    expect(
      observations.some(
        (event) => event.name === 'graphql_cache.storage_reset_required'
      )
    ).toBe(false);
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 2, engine);
    ready(engine, 'tab-a', 2, 'opened-existing');
    expect(messagesOfKind(engine, 'engine-request')).toHaveLength(1);
  });

  it('bounds the rate of repeated asset failures without ever requesting a wipe', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      assetLoadTimeoutMs: 10,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    await vi.advanceTimersByTimeAsync(2_000);
    expect(messagesOfKind(tab, 'become-owner')).toHaveLength(6);
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    const attempts = messagesOfKind(tab, 'become-owner');
    // 100 ms doubling to 30 s, then one every 30 s.
    expect(attempts.length).toBeGreaterThan(25);
    expect(attempts.length).toBeLessThan(35);
    expect(
      attempts.every((message) => message.databaseAction === 'open-existing')
    ).toBe(true);
    expect(messagesOfKind(tab, 'cache-unavailable')).toEqual([
      expect.objectContaining({ unavailableReason: 'recovery-failed' }),
    ]);
  });

  it('pauses a hidden storage-open watchdog without treating suspension as a failure', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      assetLoadTimeoutMs: 10,
      activationTimeoutMs: 10,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
    });
    const owner = new FakePort();
    const engine = new FakePort();
    await register(router, owner, 'owner');
    await attach(router, owner, 'owner', 1, engine);
    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'owner',
      ownerEpoch: 1,
    });
    engine.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'owner',
      ownerEpoch: 1,
    });
    await router.handleTabMessage(owner, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'owner',
      visible: false,
    });
    await vi.advanceTimersByTimeAsync(60_000);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      phase: 'opening-database',
    });
    expect(messagesOfKind(owner, 'terminate-engine')).toEqual([]);
    await router.handleTabMessage(owner, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'owner',
      visible: true,
    });
    await vi.advanceTimersByTimeAsync(11);
    expect(messagesOfKind(owner, 'terminate-engine')).toHaveLength(1);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'wipe-before-open',
    });
  });

  it('resumes bounded startup reads when the original owner becomes visible before readiness', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
    });
    const owner = new FakePort();
    const client = new FakePort();
    const engine = new FakePort();
    await register(router, owner, 'owner');
    await attach(router, owner, 'owner', 1, engine);
    await register(router, client, 'client');
    await router.handleTabMessage(owner, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'owner',
      visible: false,
    });
    await vi.advanceTimersByTimeAsync(1000);
    expect(messagesOfKind(client, 'cache-read-availability')).toMatchObject([
      { ownerEpoch: 1, state: 'waiting' },
      { ownerEpoch: 1, state: 'blocked' },
    ]);
    expect(messagesOfKind(owner, 'terminate-engine')).toEqual([]);
    expect(messagesOfKind(client, 'become-owner')).toEqual([]);
    expect(router.snapshot()?.state.kind).toBe('activating');
    await router.handleTabMessage(owner, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'owner',
      visible: true,
    });
    ready(engine, 'owner', 1, 'opened-existing');
    expect(messagesOfKind(client, 'cache-read-availability')).toMatchObject([
      { ownerEpoch: 1, state: 'waiting' },
      { ownerEpoch: 1, state: 'blocked' },
      { ownerEpoch: 1, state: 'ready' },
    ]);
    expect(messagesOfKind(client, 'engine-replaced')).toEqual([]);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      tabId: 'owner',
      ownerEpoch: 1,
    });
  });

  it('preserves the owner and in-flight work through repeated missed heartbeats', async () => {
    vi.useFakeTimers();
    const verifyLockHeld = vi.fn(async () => true);
    const router = new CoordinatorRouter({
      heartbeatIntervalMs: 5,
      heartbeatTimeoutMs: 7,
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: verifyLockHeld,
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await router.handleTabMessage(tab, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-a',
      request: { id: 42, kind: 'clear' },
    });
    const request = messagesOfKind(engine, 'engine-request')[0]!;

    // Background suspension can outlast every recovery attempt. A held
    // physical lock is still authoritative; silence is not owner loss.
    await vi.advanceTimersByTimeAsync(120_000);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      ownerEpoch: 1,
    });
    expect(messagesOfKind(tab, 'terminate-engine')).toHaveLength(0);
    expect(messagesOfKind(tab, 'cache-unavailable')).toHaveLength(0);
    expect(messagesOfKind(tab, 'cache-message')).toHaveLength(0);
    expect(verifyLockHeld).toHaveBeenCalledWith(
      databaseOwnerLockName('scope'),
      TEST_ENGINE_CLIENT_ID
    );
    expect(messagesOfKind(engine, 'heartbeat').length).toBeGreaterThan(5);

    const heartbeat = messagesOfKind(engine, 'heartbeat').at(-1)!;
    engine.receive({
      ...version,
      kind: 'heartbeat-ack',
      ownerEpoch: 1,
      heartbeatId: heartbeat.heartbeatId,
    });
    engine.receive({
      ...version,
      kind: 'engine-response',
      ownerEpoch: 1,
      routeId: request.routeId,
      response: {
        id: request.routeId,
        ok: true,
        result: INITIAL_CACHE_REVISION,
      },
    });
    expect(messagesOfKind(tab, 'cache-message')).toEqual([
      expect.objectContaining({
        message: { id: 42, ok: true, result: INITIAL_CACHE_REVISION },
      }),
    ]);
    expect(vi.getTimerCount()).toBe(1);
  });

  it.each([
    {
      holder: 'another build',
      clientId: 'other-build',
      action: 'open-existing',
    },
    {
      holder: 'another build, for a moment,',
      clientId: 'other-build',
      leaves: true,
      action: 'open-existing',
    },
    { holder: 'nobody', clientId: undefined, action: 'wipe-before-open' },
  ])(
    'replaces a dead engine whose lock $holder holds and then would $action',
    async ({ clientId, leaves, action }) => {
      vi.useFakeTimers();
      let holder: string | undefined = TEST_ENGINE_CLIENT_ID;
      const lockName = databaseOwnerLockName('scope');
      vi.stubGlobal('navigator', {
        locks: {
          query: async () => ({
            held:
              holder === undefined
                ? []
                : [{ name: lockName, clientId: holder }],
          }),
          request: async (
            _name: string,
            _options: LockOptions,
            callback: (lock: Lock | null) => boolean
          ) =>
            callback(
              holder === undefined ? ({ name: lockName } as Lock) : null
            ),
        },
      });
      const router = new CoordinatorRouter({
        heartbeatIntervalMs: 5,
        heartbeatTimeoutMs: 7,
        verifyTabLockHeld: async () => true,
        watchTabLock: () => () => {},
        queryHeldLockNames: async () => [],
        holdCoordinatorLock: async () => {},
      });
      const tab = new FakePort();
      await register(router, tab, 'tab-a');
      const engine = new FakePort();
      await attach(router, tab, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      await vi.advanceTimersByTimeAsync(60);
      expect(messagesOfKind(tab, 'terminate-engine')).toEqual([]);

      holder = clientId;
      await vi.advanceTimersByTimeAsync(5 + 7);
      if (leaves) holder = undefined;
      await vi.advanceTimersByTimeAsync(5 + 100);

      expect(messagesOfKind(tab, 'terminate-engine')).toEqual([
        expect.objectContaining({
          ownerEpoch: 1,
          reason: 'engine owner lock was released',
        }),
      ]);
      expect(messagesOfKind(tab, 'become-owner').at(-1)).toMatchObject({
        ownerEpoch: 2,
        databaseAction: action,
      });
      vi.unstubAllGlobals();
    }
  );

  it('ends a drain whose engine died when another build holds its lock', async () => {
    vi.useFakeTimers();
    const held = { clientId: TEST_ENGINE_CLIENT_ID };
    const router = new CoordinatorRouter({
      heartbeatIntervalMs: 5,
      heartbeatTimeoutMs: 7,
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: async (_lockName, clientId) =>
        clientId === undefined || clientId === held.clientId,
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    await register(router, new FakePort(), 'tab-b');
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await router.handleTabMessage(tab, {
      ...version,
      kind: 'graceful-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    expect(router.snapshot()?.state.kind).toBe('draining');

    held.clientId = 'other-build';
    await vi.advanceTimersByTimeAsync(7 + 5);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      tabId: 'tab-b',
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
  });

  it.each(['ack', 'drain', 'replacement'] as const)(
    'ignores a late lock probe after %s',
    async (action) => {
      vi.useFakeTimers();
      let resolveProbe!: (held: boolean) => void;
      const probe = new Promise<boolean>((resolve) => {
        resolveProbe = resolve;
      });
      const verifyOwnerLockHeld = vi.fn(() => probe);
      const router = new CoordinatorRouter({
        heartbeatIntervalMs: 5,
        heartbeatTimeoutMs: 7,
        verifyTabLockHeld: async () => true,
        verifyOwnerLockHeld,
        watchTabLock: () => () => {},
      });
      const tab = new FakePort();
      await register(router, tab, 'tab-a');
      const engine = new FakePort();
      await attach(router, tab, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      await vi.advanceTimersByTimeAsync(12);
      expect(verifyOwnerLockHeld).toHaveBeenCalledOnce();

      if (action === 'ack') {
        engine.receive({
          ...version,
          kind: 'heartbeat-ack',
          ownerEpoch: 1,
          heartbeatId: messagesOfKind(engine, 'heartbeat')[0]!.heartbeatId,
        });
      } else {
        await router.handleTabMessage(tab, {
          ...version,
          kind: action === 'drain' ? 'graceful-departure' : 'engine-lost',
          tabId: 'tab-a',
          ownerEpoch: 1,
          ...(action === 'replacement' ? { reason: 'worker failed' } : {}),
        });
        if (action === 'replacement') {
          await vi.advanceTimersByTimeAsync(0);
          const replacement = new FakePort();
          await attach(router, tab, 'tab-a', 2, replacement);
          ready(replacement, 'tab-a', 2, 'wiped-before-open');
        }
      }
      const before = router.snapshot();
      const terminations = messagesOfKind(tab, 'terminate-engine').length;
      resolveProbe(false);
      await vi.advanceTimersByTimeAsync(0);
      expect(router.snapshot()).toEqual(before);
      expect(messagesOfKind(tab, 'terminate-engine')).toHaveLength(
        terminations
      );
    }
  );

  it('retries failed lock probes without losing the owner', async () => {
    vi.useFakeTimers();
    const verifyOwnerLockHeld = vi.fn(async () => {
      throw new Error('lock service unavailable');
    });
    const router = new CoordinatorRouter({
      heartbeatIntervalMs: 5,
      heartbeatTimeoutMs: 7,
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld,
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await vi.advanceTimersByTimeAsync(36);
    expect(verifyOwnerLockHeld).toHaveBeenCalledTimes(3);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      ownerEpoch: 1,
    });
    expect(messagesOfKind(tab, 'terminate-engine')).toHaveLength(0);
    expect(vi.getTimerCount()).toBe(1);
  });

  it('uses activation deadlines and confirmed engine lock loss to terminate and wipe', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      activationTimeoutMs: 10,
      heartbeatIntervalMs: 5,
      heartbeatTimeoutMs: 7,
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: async () => false,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');

    const openingEngine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, openingEngine);
    openingEngine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    openingEngine.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    await vi.advanceTimersByTimeAsync(11);
    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: 'engine database opening watchdog timed out',
      })
    );
    expect(messagesOfKind(tabB, 'become-owner')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 2,
        databaseAction: 'wipe-before-open',
      })
    );

    const engine = new FakePort();
    await attach(router, tabB, 'tab-b', 2, engine);
    ready(engine, 'tab-b', 2, 'wiped-before-open');
    await vi.advanceTimersByTimeAsync(6);
    expect(messagesOfKind(engine, 'heartbeat')).toHaveLength(1);
    // The missed heartbeat, then the time its page has to be found gone.
    await vi.advanceTimersByTimeAsync(8 + 5);
    expect(messagesOfKind(tabB, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 2,
        reason: 'engine owner lock was released',
      })
    );
    // The second loss in a row, of an engine that answered no heartbeat.
    await vi.advanceTimersByTimeAsync(100);
    expect(router.snapshot()?.state.kind).toBe('activating');
    expect(router.snapshot()?.ownerEpoch).toBe(3);
  });

  it('keeps the database when the opening deadline finds the page gone', async () => {
    vi.useFakeTimers();
    let pageAlive = true;
    const router = new CoordinatorRouter({
      activationTimeoutMs: 10,
      verifyTabLockHeld: async () => pageAlive,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    const owner = { ...version, tabId: 'tab-a', ownerEpoch: 1 };
    engine.receive({ ...owner, kind: 'engine-assets-ready' });
    engine.receive({ ...owner, kind: 'owner-lock-acquired' });

    pageAlive = false;
    await vi.advanceTimersByTimeAsync(11);

    expect(messagesOfKind(tabB, 'become-owner')).toEqual([
      expect.objectContaining({
        ownerEpoch: 2,
        databaseAction: 'open-existing',
      }),
    ]);
  });

  it("keeps the next owner's deadline when telling the last one of its startup fails", async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      activationTimeoutMs: 10,
      assetLoadTimeoutMs: 10,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    router.connect(tabA as CoordinatorMessagePort);
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    failStartupNews(tabA);
    engine.receive({
      ...version,
      tabId: 'tab-a',
      ownerEpoch: 1,
      kind: 'engine-assets-ready',
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      tabId: 'tab-b',
      ownerEpoch: 2,
    });

    await vi.advanceTimersByTimeAsync(11);
    expect(messagesOfKind(tabB, 'terminate-engine')).toHaveLength(1);
  });

  it('keeps an owner that becomes ready while its deadline looks for its page', async () => {
    vi.useFakeTimers();
    const page = Promise.withResolvers<boolean>();
    let registered = false;
    const router = new CoordinatorRouter({
      activationTimeoutMs: 10,
      verifyTabLockHeld: () =>
        registered ? page.promise : Promise.resolve(true),
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    registered = true;
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    const owner = { ...version, tabId: 'tab-a', ownerEpoch: 1 };
    engine.receive({ ...owner, kind: 'engine-assets-ready' });
    engine.receive({ ...owner, kind: 'owner-lock-acquired' });
    await vi.advanceTimersByTimeAsync(11);
    ready(engine, 'tab-a', 1, 'opened-existing');
    page.resolve(true);
    await vi.advanceTimersByTimeAsync(0);

    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      ownerEpoch: 1,
    });
    expect(messagesOfKind(tab, 'terminate-engine')).toEqual([]);
  });

  it.each([
    ['before its page', 1],
    ['along with its page', 0],
  ])(
    'keeps the database when the owner lock of a page that leaves is released %s',
    async (_order, pageLagMs) => {
      vi.useFakeTimers();
      let pageAlive = true;
      let engineAlive = true;
      const router = new CoordinatorRouter({
        heartbeatIntervalMs: 5,
        heartbeatTimeoutMs: 7,
        verifyTabLockHeld: async () => pageAlive,
        verifyOwnerLockHeld: async () => engineAlive,
        watchTabLock: () => () => {},
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, tabB, 'tab-b');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');

      engineAlive = false;
      // The probe of the missed heartbeat finds the lock free.
      await vi.advanceTimersByTimeAsync(12);
      await vi.advanceTimersByTimeAsync(pageLagMs);
      pageAlive = false;
      await vi.advanceTimersByTimeAsync(6);

      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({
          ownerEpoch: 2,
          databaseAction: 'open-existing',
        }),
      ]);
      expect(router.snapshot()?.tabIds).toEqual(['tab-b']);
    }
  );

  describe('an owner hidden while no other tab is visible', () => {
    // tab-a owns; tab-b is hidden; then tab-a hides.
    const loneHiddenOwner = async (
      observations: Array<{ ownerEvent?: string }> = []
    ) => {
      vi.useFakeTimers();
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        verifyOwnerLockHeld: async () => true,
        watchTabLock: () => () => {},
        hiddenIdleMs: HIDDEN_OWNER_IDLE_MS,
        telemetry: { record: (event) => observations.push(event), flush() {} },
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, tabB, 'tab-b');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      const visibility = (port: FakePort, tabId: string, visible: boolean) =>
        router.handleTabMessage(port as CoordinatorMessagePort, {
          ...version,
          kind: 'tab-visibility',
          tabId,
          visible,
        });
      await visibility(tabB, 'tab-b', false);
      await visibility(tabA, 'tab-a', false);
      return { router, tabA, tabB, engine, visibility };
    };

    it('keeps serving until the idle limit, then drains', async () => {
      const observations: Array<{ ownerEvent?: string }> = [];
      const { router, engine } = await loneHiddenOwner(observations);
      await vi.advanceTimersByTimeAsync(HIDDEN_OWNER_IDLE_MS - 1);
      expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
      expect(router.snapshot()?.state.kind).toBe('active');
      await vi.advanceTimersByTimeAsync(1);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
      expect(
        observations.filter(({ ownerEvent }) =>
          ownerEvent?.startsWith('hidden-')
        )
      ).toMatchObject([
        {
          ownerEvent: 'hidden-drain-idle-limit',
          durationMs: HIDDEN_OWNER_IDLE_MS,
        },
      ]);
    });

    it('keeps its engine when its tab is shown again within the limit', async () => {
      const { router, tabA, engine, visibility } = await loneHiddenOwner();
      await vi.advanceTimersByTimeAsync(5_000);
      await visibility(tabA, 'tab-a', true);
      await vi.advanceTimersByTimeAsync(HIDDEN_OWNER_IDLE_MS);
      expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
      expect(router.snapshot()?.state).toMatchObject({
        kind: 'active',
        ownerEpoch: 1,
      });
    });

    it('drains at once for another tab shown after its second', async () => {
      const { tabB, engine, visibility } = await loneHiddenOwner();
      await vi.advanceTimersByTimeAsync(30_000);
      expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
      await visibility(tabB, 'tab-b', true);
      await vi.advanceTimersByTimeAsync(0);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    });

    it('drains at the end of its second for another tab shown within it', async () => {
      const { tabB, engine, visibility } = await loneHiddenOwner();
      await vi.advanceTimersByTimeAsync(400);
      await visibility(tabB, 'tab-b', true);
      await vi.advanceTimersByTimeAsync(599);
      expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    });

    it('drains at once for a visible tab that opens after its second', async () => {
      const { router, engine } = await loneHiddenOwner();
      await vi.advanceTimersByTimeAsync(30_000);
      await register(router, new FakePort(), 'tab-c');
      await vi.advanceTimersByTimeAsync(0);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    });

    it('keeps a drain once due when the other tab hides again', async () => {
      const { tabB, engine, visibility } = await loneHiddenOwner();
      await vi.advanceTimersByTimeAsync(400);
      await visibility(tabB, 'tab-b', true);
      await vi.advanceTimersByTimeAsync(300);
      await visibility(tabB, 'tab-b', false);
      await vi.advanceTimersByTimeAsync(300);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    });

    it('keeps an owner that became ready while hidden and alone', async () => {
      vi.useFakeTimers();
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        verifyOwnerLockHeld: async () => true,
        watchTabLock: () => () => {},
        hiddenIdleMs: HIDDEN_OWNER_IDLE_MS,
      });
      const tabA = new FakePort();
      await register(router, tabA, 'tab-a');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      await router.handleTabMessage(tabA as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId: 'tab-a',
        visible: false,
      });
      await vi.advanceTimersByTimeAsync(5_000);
      ready(engine, 'tab-a', 1, 'opened-existing');
      await vi.advanceTimersByTimeAsync(0);
      expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
      expect(router.snapshot()?.state.kind).toBe('active');
      await vi.advanceTimersByTimeAsync(HIDDEN_OWNER_IDLE_MS - 5_000);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    });
  });

  it.each([
    { agent: { userAgent: 'Mozilla/5.0', userAgentData: {} }, keeps: true },
    {
      agent: {
        userAgent:
          'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0',
      },
      keeps: true,
    },
    {
      agent: {
        userAgent:
          'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15',
      },
      keeps: false,
    },
    {
      agent: {
        userAgent:
          'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) FxiOS/140.0 Mobile/15E148 Safari/605.1.15',
      },
      keeps: false,
    },
    {
      agent: {
        userAgent:
          'Mozilla/5.0 (Android 15; Mobile; rv:140.0) Gecko/140.0 Firefox/140.0',
      },
      keeps: false,
    },
  ])(
    'keeps a hidden owner where pages freeze only after saying so: $agent.userAgent',
    ({ agent, keeps }) => {
      expect(keepsHiddenOwners(agent)).toBe(keeps);
    }
  );

  it('drains a hidden owner only once it stayed hidden for a second', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    const show = (visible: boolean) =>
      router.handleTabMessage(tabA as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId: 'tab-a',
        visible,
      });

    for (let looks = 0; looks < 3; looks += 1) {
      await show(false);
      await vi.advanceTimersByTimeAsync(999);
      await show(true);
      await vi.advanceTimersByTimeAsync(400);
    }
    expect(router.snapshot()?.state.kind).toBe('active');
    expect(messagesOfKind(tabB, 'cache-read-availability')).toEqual([]);

    await show(false);
    await vi.advanceTimersByTimeAsync(500);
    // Neither a repeated report nor another page starts the second over.
    await show(false);
    await register(router, new FakePort(), 'tab-c');
    await vi.advanceTimersByTimeAsync(499);
    expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    expect(router.snapshot()?.state.kind).toBe('draining');
  });

  it.each([
    { hiddenMs: 999, drains: false },
    { hiddenMs: 1_000, drains: true },
  ])(
    'counts the second of an owner from when its page hid during its startup (hidden for $hiddenMs ms)',
    async ({ hiddenMs, drains }) => {
      vi.useFakeTimers();
      const router = new CoordinatorRouter({
        verifyTabLockHeld: async () => true,
        verifyOwnerLockHeld: async () => true,
        watchTabLock: () => () => {},
      });
      const tabA = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, new FakePort(), 'tab-b');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      const show = (visible: boolean) =>
        router.handleTabMessage(tabA as CoordinatorMessagePort, {
          ...version,
          kind: 'tab-visibility',
          tabId: 'tab-a',
          visible,
        });
      await show(false);
      await vi.advanceTimersByTimeAsync(hiddenMs);
      ready(engine, 'tab-a', 1, 'opened-existing');
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(
        drains ? 1 : 0
      );
      if (drains) return;

      await show(true);
      await vi.advanceTimersByTimeAsync(10_000);
      expect(router.snapshot()?.state.kind).toBe('active');
      await show(false);
      await vi.advanceTimersByTimeAsync(1_000);
      expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
    }
  );

  it('drains an owner that hid during its startup once the rest of its second is over', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, new FakePort(), 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'tab-a',
      visible: false,
    });
    await vi.advanceTimersByTimeAsync(600);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await vi.advanceTimersByTimeAsync(399);
    expect(messagesOfKind(engine, 'drain-engine')).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(messagesOfKind(engine, 'drain-engine')).toHaveLength(1);
  });

  it('forgets the second of an owner that ends while hidden', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    const visibility = (port: FakePort, tabId: string, visible: boolean) =>
      router.handleTabMessage(port as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId,
        visible,
      });
    await visibility(tabA, 'tab-a', false);
    await vi.advanceTimersByTimeAsync(900);
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'navigation-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'pagehide',
    });
    const nextEngine = new FakePort();
    await attach(router, tabB, 'tab-b', 2, nextEngine);
    ready(nextEngine, 'tab-b', 2, 'opened-existing');
    await visibility(tabB, 'tab-b', false);
    await vi.advanceTimersByTimeAsync(999);
    expect(messagesOfKind(nextEngine, 'drain-engine')).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(messagesOfKind(nextEngine, 'drain-engine')).toHaveLength(1);
  });

  it('refuses a write no owner took in thirty seconds of some page being visible', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      verifyOwnerLockHeld: async () => true,
      watchTabLock: () => () => {},
      ownerLockWaitTimeoutMs: 1_000_000,
      assetLoadTimeoutMs: 1_000_000,
    });
    const tabA = new FakePort();
    await register(router, tabA, 'tab-a');
    const show = (visible: boolean) =>
      router.handleTabMessage(tabA as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId: 'tab-a',
        visible,
      });
    const enqueue = (id: number) =>
      router.handleTabMessage(tabA as CoordinatorMessagePort, {
        ...version,
        kind: 'cache-request',
        tabId: 'tab-a',
        request: {
          id,
          kind: 'enqueue-optimistic-mutation',
          uuid: `00000000-0000-4000-8000-00000000000${id}`,
          query: 'mutation Enqueue { enqueue }',
          data: { enqueue: true },
          createdAtMs: 1,
          owner: 'tab-a',
          nowMs: 1,
          leaseExpiresAtMs: 300_001,
        },
      });
    const refusals = () =>
      messagesOfKind(tabA, 'cache-message').map(({ message }) => message);

    await enqueue(1);
    await vi.advanceTimersByTimeAsync(20_000);
    await enqueue(2);
    await show(false);
    // Nobody waits: the write is kept for a visible page.
    await vi.advanceTimersByTimeAsync(300_000);
    await show(true);
    await vi.advanceTimersByTimeAsync(9_999);
    expect(refusals()).toEqual([]);

    await vi.advanceTimersByTimeAsync(1);
    const refusal = {
      ok: false,
      error: 'cache write timeout: no owner took it',
      errorCode: 'write-not-admitted',
    };
    expect(refusals()).toEqual([{ id: 1, ...refusal }]);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(refusals()).toEqual([
      { id: 1, ...refusal },
      { id: 2, ...refusal },
    ]);
    expect(router.snapshot()?.queuedRequestCount).toBe(0);
  });

  describe('when a drain does not end', () => {
    async function drainOwner(
      options: {
        lockHeld?: () => Promise<boolean>;
        successor?: boolean;
        wait?: () => Promise<void>;
      } = {}
    ) {
      vi.useFakeTimers();
      const router = new CoordinatorRouter({
        heartbeatIntervalMs: 5,
        heartbeatTimeoutMs: 7,
        hideGraceMs: 1,
        verifyTabLockHeld: async () => true,
        verifyOwnerLockHeld: options.lockHeld ?? (async () => true),
        watchTabLock: () => () => {},
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      await register(router, tabA, 'tab-a');
      if (options.successor !== false) await register(router, tabB, 'tab-b');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      const show = (tabId: string, port: FakePort, visible: boolean) =>
        router.handleTabMessage(port as CoordinatorMessagePort, {
          ...version,
          kind: 'tab-visibility',
          tabId,
          visible,
        });
      await options.wait?.();
      await show('tab-a', tabA, false);
      await vi.advanceTimersByTimeAsync(1);
      expect(router.snapshot()?.state.kind).toBe('draining');
      return { router, tabA, tabB, engine, show };
    }

    it('ends a stuck engine as a leaving page ends one', async () => {
      const { router, tabA, tabB } = await drainOwner();
      await vi.advanceTimersByTimeAsync(20);
      expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([]);

      await vi.advanceTimersByTimeAsync(1);
      expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
        expect.objectContaining({
          ownerEpoch: 1,
          reason: 'engine drain timed out',
        }),
      ]);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({
          ownerEpoch: 2,
          databaseAction: 'open-existing',
        }),
      ]);
      // The page only lost its engine.
      expect(router.snapshot()?.tabIds).toEqual(['tab-a', 'tab-b']);
    });

    it('lets a drain that ends in time end by itself', async () => {
      const { router, tabA, engine } = await drainOwner();
      await vi.advanceTimersByTimeAsync(20);
      engine.receive({
        ...version,
        kind: 'engine-drained',
        tabId: 'tab-a',
        ownerEpoch: 1,
      });
      await vi.advanceTimersByTimeAsync(100);
      expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
        expect.objectContaining({ reason: 'visibility handoff drained' }),
      ]);
      expect(router.snapshot()?.ownerEpoch).toBe(2);
    });

    it('keeps the database of an engine that died, or closed it unheard', async () => {
      const { tabB } = await drainOwner({ lockHeld: async () => false });
      // One look at its lock, then the time a leaving page gets.
      await vi.advanceTimersByTimeAsync(11);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({
          ownerEpoch: 2,
          databaseAction: 'open-existing',
        }),
      ]);
    });

    it('lets an engine end its drain after its lock was found free', async () => {
      const { router, tabA, engine } = await drainOwner({
        lockHeld: async () => false,
      });
      await vi.advanceTimersByTimeAsync(11);
      engine.receive({
        ...version,
        kind: 'engine-drained',
        tabId: 'tab-a',
        ownerEpoch: 1,
      });
      await vi.advanceTimersByTimeAsync(100);
      expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
        expect.objectContaining({ reason: 'visibility handoff drained' }),
      ]);
      expect(router.snapshot()?.ownerEpoch).toBe(2);
    });

    it('ends an engine that died, hidden while its lock was looked for', async () => {
      const heartbeatProbe = Promise.withResolvers<boolean>();
      const lockHeld = vi
        .fn<() => Promise<boolean>>()
        .mockReturnValueOnce(heartbeatProbe.promise)
        .mockResolvedValue(false);
      const { tabB } = await drainOwner({
        lockHeld,
        wait: async () => {
          await vi.advanceTimersByTimeAsync(12);
          expect(lockHeld).toHaveBeenCalledTimes(1);
        },
      });
      heartbeatProbe.resolve(false);
      await vi.advanceTimersByTimeAsync(12);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({
          ownerEpoch: 2,
          databaseAction: 'open-existing',
        }),
      ]);
    });

    it('takes a lock query that fails for a held lock', async () => {
      const { tabB } = await drainOwner({
        lockHeld: async () => {
          throw new Error('locks unavailable');
        },
      });
      await vi.advanceTimersByTimeAsync(21);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({ databaseAction: 'open-existing' }),
      ]);
    });

    it('counts no time while no page is shown', async () => {
      const { router, tabA, show } = await drainOwner({ successor: false });
      await vi.advanceTimersByTimeAsync(1_000);
      expect(router.snapshot()?.state.kind).toBe('draining');

      // Being hidden now and then adds to it, but does not start it over.
      for (let shown = 0; shown < 5; shown += 1) {
        await show('tab-a', tabA, true);
        await vi.advanceTimersByTimeAsync(4);
        await show('tab-a', tabA, false);
        await vi.advanceTimersByTimeAsync(100);
      }
      expect(router.snapshot()?.state.kind).toBe('draining');
      await show('tab-a', tabA, true);
      await vi.advanceTimersByTimeAsync(1);
      expect(messagesOfKind(tabA, 'become-owner')).toHaveLength(2);
    });
  });

  it.each(['a late answer', 'its page being hidden', 'a departure'] as const)(
    'ends an owner whose lock was released in spite of %s',
    async (event) => {
      vi.useFakeTimers();
      const router = new CoordinatorRouter({
        heartbeatIntervalMs: 5,
        heartbeatTimeoutMs: 7,
        verifyTabLockHeld: async () => true,
        verifyOwnerLockHeld: async () => false,
        watchTabLock: () => () => {},
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, tabB, 'tab-b');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      await vi.advanceTimersByTimeAsync(12);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([]);

      if (event === 'a late answer')
        engine.receive({
          ...version,
          kind: 'heartbeat-ack',
          ownerEpoch: 1,
          heartbeatId: messagesOfKind(engine, 'heartbeat')[0]?.heartbeatId,
        });
      else
        await router.handleTabMessage(tabA as CoordinatorMessagePort, {
          ...version,
          tabId: 'tab-a',
          ...(event === 'a departure'
            ? { kind: 'graceful-departure', ownerEpoch: 1 }
            : { kind: 'tab-visibility', visible: false }),
        });
      await vi.advanceTimersByTimeAsync(5);

      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({
          ownerEpoch: 2,
          databaseAction: 'wipe-before-open',
        }),
      ]);
    }
  );

  it.each([
    { failures: 1, databaseAction: 'open-existing' },
    { failures: Number.POSITIVE_INFINITY, databaseAction: 'wipe-before-open' },
  ])(
    'looks for the page of a silent owner again when looking fails $failures times',
    async ({ failures, databaseAction }) => {
      vi.useFakeTimers();
      let left = 0;
      const router = new CoordinatorRouter({
        heartbeatIntervalMs: 5,
        heartbeatTimeoutMs: 7,
        verifyTabLockHeld: async () => {
          if (left === 0) return true;
          left -= 1;
          if (left > 0) throw new Error('lock service unavailable');
          left = 1;
          return false;
        },
        verifyOwnerLockHeld: async () => false,
        watchTabLock: () => () => {},
      });
      const tabA = new FakePort();
      const tabB = new FakePort();
      await register(router, tabA, 'tab-a');
      await register(router, tabB, 'tab-b');
      const engine = new FakePort();
      await attach(router, tabA, 'tab-a', 1, engine);
      ready(engine, 'tab-a', 1, 'opened-existing');
      left = failures + 1;
      await vi.advanceTimersByTimeAsync(12 + 5);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([]);

      await vi.advanceTimersByTimeAsync(10);
      expect(messagesOfKind(tabB, 'become-owner')).toEqual([
        expect.objectContaining({ ownerEpoch: 2, databaseAction }),
      ]);
    }
  );

  it('arms one deadline when telling another tab of its startup fails', async () => {
    vi.useFakeTimers();
    const verifyTabLockHeld = vi.fn(async () => true);
    const router = new CoordinatorRouter({
      ownerLockWaitTimeoutMs: 10,
      verifyTabLockHeld,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    router.connect(tabB as CoordinatorMessagePort);
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    failStartupNews(tabB);
    engine.receive({
      ...version,
      tabId: 'tab-a',
      ownerEpoch: 1,
      kind: 'engine-assets-ready',
    });
    expect(router.snapshot()?.tabIds).toEqual(['tab-a']);
    ready(engine, 'tab-a', 1, 'opened-existing');
    verifyTabLockHeld.mockClear();

    await vi.advanceTimersByTimeAsync(11);
    expect(verifyTabLockHeld).not.toHaveBeenCalled();
  });

  it('ends the read wait of the next owner when showing a tab ends the starting one', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      handoffReadTimeoutMs: 10,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    router.connect(tabA as CoordinatorMessagePort);
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const show = (port: FakePort, tabId: string, visible: boolean) =>
      router.handleTabMessage(port as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId,
        visible,
      });
    await show(tabA, 'tab-a', false);
    await show(tabB, 'tab-b', false);
    failStartupNews(tabA);
    await show(tabB, 'tab-b', true);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      tabId: 'tab-b',
      ownerEpoch: 2,
    });

    await vi.advanceTimersByTimeAsync(11);
    expect(
      messagesOfKind(tabB, 'cache-read-availability').at(-1)
    ).toMatchObject({ ownerEpoch: 2, state: 'blocked' });
  });

  it('fails its owner without arming a watchdog when heartbeat send fails', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      heartbeatIntervalMs: 5,
      heartbeatTimeoutMs: 7,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    engine.throwKinds.add('heartbeat');

    await vi.advanceTimersByTimeAsync(5);

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: expect.stringContaining('heartbeat send failed'),
      })
    );
    expect(messagesOfKind(engine, 'heartbeat')).toHaveLength(0);
    expect(vi.getTimerCount()).toBe(1);
  });

  it('accepts heartbeat acknowledgements and rearms the watchdog', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      heartbeatIntervalMs: 5,
      heartbeatTimeoutMs: 7,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    await vi.advanceTimersByTimeAsync(5);
    const ping = messagesOfKind(engine, 'heartbeat')[0] as unknown as {
      heartbeatId: number;
    };
    engine.receive({
      ...version,
      kind: 'heartbeat-ack',
      ownerEpoch: 1,
      heartbeatId: ping.heartbeatId,
    });
    await vi.advanceTimersByTimeAsync(6);

    expect(messagesOfKind(tab, 'terminate-engine')).toHaveLength(0);
    expect(messagesOfKind(engine, 'heartbeat')).toHaveLength(2);
  });

  it('uses liveness watcher release as the correctness path', async () => {
    const releases = new Map<string, () => void>();
    const cancels: string[] = [];
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: (lockName, onReleased) => {
        releases.set(lockName, onReleased);
        return () => cancels.push(lockName);
      },
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    const tabC = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    await register(router, tabC, 'tab-c');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    releases.get('graphql-cache-tab:scope:tab-b')?.();
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'active',
      tabId: 'tab-a',
    });
    releases.get('graphql-cache-tab:scope:tab-a')?.();
    await Promise.resolve();

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: 'tab liveness lock was released',
      })
    );
    expect(tabA.events.indexOf('post:terminate-engine')).toBeLessThan(
      tabA.events.indexOf('close')
    );
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
    expect(cancels).toEqual(
      expect.arrayContaining([
        'graphql-cache-tab:scope:tab-a',
        'graphql-cache-tab:scope:tab-b',
      ])
    );
  });

  it('removes a gracefully retiring owner before liveness-loss re-election', async () => {
    const releases = new Map<string, () => void>();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: (lockName, onReleased) => {
        releases.set(lockName, onReleased);
        return () => undefined;
      },
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'graceful-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    releases.get('graphql-cache-tab:scope:tab-a')?.();
    await Promise.resolve();

    expect(router.snapshot()?.tabIds).toEqual(['tab-b']);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      tabId: 'tab-b',
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
  });

  it('lets a page leave gracefully while its engine is still opening', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    expect(messagesOfKind(tabA, 'become-owner')).toHaveLength(1);

    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'graceful-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });

    expect(messagesOfKind(tabA, 'terminate-engine')).toEqual([
      expect.objectContaining({ ownerEpoch: 1 }),
    ]);
    expect(tabA.closed).toBe(true);
    expect(router.snapshot()).toMatchObject({
      tabIds: ['tab-b'],
      protocolViolations: 0,
      state: {
        kind: 'activating',
        tabId: 'tab-b',
        ownerEpoch: 2,
        databaseAction: 'open-existing',
      },
    });
  });

  it('drops a page that navigates away before it knows its epoch ended', async () => {
    const router = new CoordinatorRouter({
      hideGraceMs: 0,
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    await register(router, tabA, 'tab-a');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    const visibility = (visible: boolean) =>
      router.handleTabMessage(tabA as CoordinatorMessagePort, {
        ...version,
        kind: 'tab-visibility',
        tabId: 'tab-a',
        visible,
      });
    await visibility(false);
    await vi.waitFor(() =>
      expect(router.snapshot()?.state.kind).toBe('draining')
    );
    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    await visibility(true);
    expect(router.snapshot()?.ownerEpoch).toBe(2);

    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'navigation-departure',
      tabId: 'tab-a',
      ownerEpoch: 1,
      reason: 'pagehide',
    });

    expect(router.snapshot()).toMatchObject({
      tabIds: [],
      protocolViolations: 0,
      state: { kind: 'waiting-for-tab', nextDatabaseAction: 'open-existing' },
    });
    expect(tabA.closed).toBe(true);
  });

  it('terminates a live owner before dropping a MessagePort on messageerror', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    router.connect(tabA as CoordinatorMessagePort);
    tabA.receive({
      ...version,
      kind: 'register-tab',
      scope: 'scope',
      tabId: 'tab-a',
      livenessLockName: 'graphql-cache-tab:scope:tab-a',
      visible: true,
      buildTime: 0,
    });
    await vi.waitFor(() =>
      expect(messagesOfKind(tabA, 'registered')).toHaveLength(1)
    );
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    tabA.onmessageerror?.();
    await Promise.resolve();

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: 'tab MessagePort messageerror',
      })
    );
    expect(tabA.events.indexOf('post:terminate-engine')).toBeLessThan(
      tabA.events.indexOf('close')
    );
    // The tab hears that this connection ended, and makes another.
    expect(messagesOfKind(tabA, 'connection-closed')).toEqual([
      expect.objectContaining({ reason: 'tab MessagePort messageerror' }),
    ]);
    expect(tabA.events.indexOf('post:connection-closed')).toBeLessThan(
      tabA.events.indexOf('close')
    );
    expect(messagesOfKind(tabB, 'connection-closed')).toEqual([]);
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'open-existing',
    });
  });

  it('fails the current owner on an engine envelope route-tuple mismatch', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'different-tab',
      ownerEpoch: 1,
    });
    await Promise.resolve();

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: 'engine envelope owner tuple does not match its direct route',
      })
    );
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'wipe-before-open',
    });
  });

  it('fences an engine-originated topology error code instead of forwarding it', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    await router.handleTabMessage(tabB as CoordinatorMessagePort, {
      ...version,
      kind: 'cache-request',
      tabId: 'tab-b',
      request: { id: 8, kind: 'clear' },
    });
    const route = messagesOfKind(engine, 'engine-request')[0] as unknown as {
      routeId: number;
    };

    // Enter through the router's direct engine port. Its strict envelope
    // validation must fence the owner; this is not merely a runtime unit path.
    engine.receive({
      ...version,
      kind: 'engine-response',
      ownerEpoch: 1,
      routeId: route.routeId,
      response: {
        id: route.routeId,
        ok: false,
        error: 'forged topology loss',
        errorCode: 'owner-epoch-lost',
      },
    });
    await Promise.resolve();

    expect(messagesOfKind(tabB, 'cache-message')).toContainEqual(
      expect.objectContaining({
        message: expect.objectContaining({
          id: 8,
          ok: false,
          error: expect.stringContaining('invalid engine envelope'),
          errorCode: 'owner-epoch-lost',
        }),
      })
    );
    expect(messagesOfKind(tabB, 'cache-message')).not.toContainEqual(
      expect.objectContaining({
        message: expect.objectContaining({ error: 'forged topology loss' }),
      })
    );
    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        ownerEpoch: 1,
        reason: expect.stringContaining('invalid engine envelope'),
      })
    );
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'wipe-before-open',
    });
  });

  it('fails instead of clearing watchdogs for unexpected current engine-drained', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');

    engine.receive({
      ...version,
      kind: 'engine-drained',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    await Promise.resolve();

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        reason: 'unexpected engine-drained from current direct route',
      })
    );
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'wipe-before-open',
    });
  });

  it('treats malformed current-engine messages as uncertain owner loss', async () => {
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => {},
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');
    const engine = new FakePort();
    await attach(router, tabA, 'tab-a', 1, engine);

    engine.receive({
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    engine.receive({
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'tab-a',
      ownerEpoch: 1,
    });
    engine.receive({ kind: 'engine-ready', ownerEpoch: 1 });
    await Promise.resolve();

    expect(messagesOfKind(tabA, 'terminate-engine')).toContainEqual(
      expect.objectContaining({
        reason: expect.stringContaining('invalid engine envelope'),
      })
    );
    expect(router.snapshot()?.state).toMatchObject({
      kind: 'activating',
      ownerEpoch: 2,
      databaseAction: 'wipe-before-open',
    });
  });
});

describe('registration acknowledgement', () => {
  const newRouter = () =>
    new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
    });
  const registered = (port: FakePort) => messagesOfKind(port, 'registered');

  it("tells a joining tab when another visible tab's engine runs", async () => {
    const router = newRouter();
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await register(router, tabB, 'tab-b');

    expect(registered(tabA)).toEqual([
      { ...version, kind: 'registered', tabId: 'tab-a' },
    ]);
    expect(registered(tabB)).toEqual([
      { ...version, kind: 'registered', tabId: 'tab-b', ownerElsewhere: true },
    ]);
  });

  it('names the one lock it holds for its life, once it holds it', async () => {
    const held = Promise.withResolvers<void>();
    const holdCoordinatorLock = vi.fn((_lockName: string) => held.promise);
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock,
    });
    const tabA = new FakePort();
    const tabB = new FakePort();
    const registering = register(router, tabA, 'tab-a');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(registered(tabA)).toEqual([]);

    held.resolve();
    await registering;
    await register(router, tabB, 'tab-b');
    expect(holdCoordinatorLock).toHaveBeenCalledOnce();
    const [[coordinatorLockName]] = holdCoordinatorLock.mock.calls;
    expect(coordinatorLockName).toMatch(/^graphql-cache-coordinator:.+/);
    expect([...registered(tabA), ...registered(tabB)]).toMatchObject([
      { tabId: 'tab-a', coordinatorLockName },
      { tabId: 'tab-b', coordinatorLockName },
    ]);
  });

  it('ends the older coordinators of its build, and no other', async () => {
    const lockOf = (buildTime: number, generation: number, id: string) =>
      coordinatorLivenessLockName(
        { scope: 'scope', buildTime, generation },
        id
      );
    const locks = [
      lockOf(0, 0, 'first'),
      lockOf(0, 4, 'second'),
      lockOf(1, 4, 'other-build'),
      'graphql-cache-tab:scope:tab-a',
    ];
    const stealLock = vi.fn(async (_lockName: string) => {});
    const endCoordinator = vi.fn();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async (lockName) => {
        locks.push(lockName);
      },
      queryHeldLockNames: async () => locks,
      stealLock,
      endCoordinator,
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a', 0, 5);

    expect(stealLock.mock.calls).toEqual([
      [lockOf(0, 0, 'first')],
      [lockOf(0, 4, 'second')],
    ]);
    expect(registered(tab)).toMatchObject([
      {
        coordinatorLockName: lockOf(
          0,
          5,
          locks.at(-1)?.split(':').at(-1) ?? ''
        ),
      },
    ]);
    expect(endCoordinator).not.toHaveBeenCalled();
  });

  it('ends itself when a newer coordinator of its build runs', async () => {
    const endCoordinator = vi.fn();
    const stealLock = vi.fn(async (_lockName: string) => {});
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async () => {},
      queryHeldLockNames: async () => [
        'graphql-cache-coordinator:scope:0:0:first',
        'graphql-cache-coordinator:scope:0:6:newer',
      ],
      stealLock,
      endCoordinator,
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a', 0, 5);

    expect(endCoordinator).toHaveBeenCalledOnce();
    expect(stealLock).not.toHaveBeenCalled();
    expect(registered(tab)).toEqual([]);
    expect(messagesOfKind(tab, 'connection-closed')).toHaveLength(1);
  });

  it('tells its tabs and ends when its lock is taken from it', async () => {
    const endCoordinator = vi.fn();
    const lost: (() => void)[] = [];
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async (_lockName, onLost) => {
        lost.push(onLost);
      },
      queryHeldLockNames: async () => [],
      endCoordinator,
    });
    const tabs = [new FakePort(), new FakePort()];
    for (const [index, tab] of tabs.entries())
      await register(router, tab, `tab-${index}`);
    expect(lost).toHaveLength(1);
    lost[0]?.();
    lost[0]?.();

    expect(endCoordinator).toHaveBeenCalledOnce();
    for (const tab of tabs)
      expect(messagesOfKind(tab, 'connection-closed')).toHaveLength(1);
    const late = new FakePort();
    await register(router, late, 'tab-late');
    expect(registered(late)).toEqual([]);
    expect(messagesOfKind(late, 'connection-closed')).toHaveLength(1);
  });

  it('has its engine close the database, and answers who is registering, as it ends', async () => {
    const lost: (() => void)[] = [];
    const probe = Promise.withResolvers<boolean>();
    let probes = 0;
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => (probes++ === 0 ? true : probe.promise),
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async (_lockName, onLost) => {
        lost.push(onLost);
      },
      queryHeldLockNames: async () => [],
      endCoordinator: () => {},
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    const engine = new FakePort();
    await attach(router, tab, 'tab-a', 1, engine);
    ready(engine, 'tab-a', 1, 'opened-existing');
    const joining = new FakePort();
    const joined = register(router, joining, 'tab-b');
    lost[0]?.();

    expect(messagesOfKind(engine, 'drain-engine')).toMatchObject([
      { ownerEpoch: 1 },
    ]);
    expect(messagesOfKind(joining, 'connection-closed')).toHaveLength(1);
    probe.resolve(true);
    await joined;
    expect(registered(joining)).toEqual([]);
  });

  it('does not take a page that was told the holder is gone for a coordinator', async () => {
    vi.stubGlobal('navigator', {
      locks: {
        query: async () => ({
          held: [
            {
              name: 'graphql-cache-coordinator:scope:0:6:gone',
              mode: 'shared',
            },
            {
              name: 'graphql-cache-coordinator:scope:0:5:runs',
              mode: 'exclusive',
            },
          ],
        }),
      },
    });
    expect(await queryHeldLockNames()).toEqual([
      'graphql-cache-coordinator:scope:0:5:runs',
    ]);
    vi.unstubAllGlobals();
  });

  it('serves its tabs where the browser never lists its locks', async () => {
    vi.useFakeTimers();
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async () => {},
      queryHeldLockNames: () => new Promise<string[]>(() => {}),
      endCoordinator: () => {},
    });
    const tab = new FakePort();
    const joined = register(router, tab, 'tab-a');
    await vi.advanceTimersByTimeAsync(5_000);
    await joined;
    expect(registered(tab)).toHaveLength(1);
    vi.useRealTimers();
  });

  it('serves its tabs when it cannot end an older coordinator', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async () => {},
      queryHeldLockNames: async () => [
        'graphql-cache-coordinator:scope:0:0:first',
      ],
      stealLock: async () => {
        throw new Error('refused');
      },
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a', 0, 5);
    expect(registered(tab)).toMatchObject([{ tabId: 'tab-a' }]);
  });

  it('registers a tab without a lock name when the lock is refused', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
      holdCoordinatorLock: async () => {
        throw new Error('refused');
      },
    });
    const tab = new FakePort();
    await register(router, tab, 'tab-a');
    expect(registered(tab)).toEqual([
      { ...version, kind: 'registered', tabId: 'tab-a' },
    ]);
  });

  it('says nothing of a hidden owner, which a joining visible tab takes over', async () => {
    const router = newRouter();
    const tabA = new FakePort();
    const tabB = new FakePort();
    await register(router, tabA, 'tab-a');
    await router.handleTabMessage(tabA as CoordinatorMessagePort, {
      ...version,
      kind: 'tab-visibility',
      tabId: 'tab-a',
      visible: false,
    });
    await register(router, tabB, 'tab-b');

    expect(registered(tabB)).toEqual([
      { ...version, kind: 'registered', tabId: 'tab-b' },
    ]);
  });
});

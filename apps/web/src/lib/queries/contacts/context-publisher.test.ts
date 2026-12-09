import type {
  PeopleContextState,
  PeopleContextUpdate,
  PeopleSearch,
} from '@graphql-cache/people/generated';
import {
  NATIVE_LEGACY_POLICIES,
  readByNativeHost,
} from '@graphql-cache/people/test-support';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { expect, it, vi } from 'vitest';
import { EMPTY_PERSON_FACTS, type PersonFacts } from './context-facts';
import {
  ContactContextCanceled,
  ContactContextPublisher,
} from './context-publisher';
import { recordPeoplePolicy } from './host-policy';

const SCOPE = {
  identity: 'macro|viewer@example.com',
  storageGeneration: '00000000-0000-4000-8000-000000000001',
};
const FIRST = { ...EMPTY_PERSON_FACTS, lastInteractionMs: 1 };
const SECOND = { ...EMPTY_PERSON_FACTS, lastInteractionMs: 2 };

// Publication/epoch behavior is also covered by real native and OPFS engine tests.
// This port controls ack loss/interleaving, which those engines cannot schedule.
function cachePort() {
  let state: PeopleContextState = { kind: 'missing' };
  let revision = 0;
  const rows = new Map<string, { epoch: string; facts: PersonFacts }>();
  const writes: PeopleContextUpdate[] = [];
  return {
    rows,
    writes,
    state: () => state,
    context: vi.fn(async () => state),
    update: vi.fn(async (update: PeopleContextUpdate) => {
      writes.push(update);
      const oldEpoch = state.kind === 'missing' ? null : state.epoch;
      if (update.action.kind === 'begin') {
        if (update.action.previousEpoch !== oldEpoch)
          throw new Error('contact search context changed');
        state = { kind: 'building', epoch: update.epoch };
      } else {
        if (update.epoch !== oldEpoch)
          throw new Error('contact search context changed');
        if (update.action.kind === 'patch') {
          expect(update.action.updates.length).toBeLessThanOrEqual(500);
          for (const patch of update.action.updates)
            rows.set(patch.userId, { epoch: update.epoch, facts: patch.facts });
        } else state = { kind: 'ready', epoch: update.epoch };
      }
      return parseCacheRevision(String(++revision));
    }),
  };
}

it('publishes a large snapshot in bounded writes, then only changed and removed peers', async () => {
  const cache = cachePort();
  const publisher = new ContactContextPublisher(cache, SCOPE, () => true);
  const source = new Map<string, PersonFacts>();
  for (let i = 0; i < 1201; i++)
    source.set(`macro|peer${i}@example.com`, FIRST);
  publisher.replace(source);
  expect(await publisher.flush()).toBe('ready');
  expect(
    cache.writes.map((write) =>
      write.action.kind === 'patch'
        ? write.action.updates.length
        : write.action.kind
    )
  ).toEqual(['begin', 500, 500, 201, 'commit']);
  const changed = new Map(source);
  changed.set('macro|peer0@example.com', SECOND);
  changed.delete('macro|peer1@example.com');
  cache.writes.length = 0;
  publisher.replace(changed);
  await publisher.flush();
  expect(cache.writes.map((write) => write.action)).toEqual([
    {
      kind: 'patch',
      updates: [
        { userId: 'macro|peer0@example.com', facts: SECOND },
        { userId: 'macro|peer1@example.com', facts: EMPTY_PERSON_FACTS },
      ],
    },
  ]);
  publisher.replace(new Map(changed));
  await publisher.flush();
  expect(cache.writes).toHaveLength(1);
});

it('discards a context snapshot captured before a session transition', async () => {
  const cache = cachePort();
  const entered = Promise.withResolvers<void>();
  const state = Promise.withResolvers<PeopleContextState>();
  cache.context.mockImplementationOnce(() => {
    entered.resolve();
    return state.promise;
  });
  const publisher = new ContactContextPublisher(cache, SCOPE, () => true);
  publisher.replace(new Map([['macro|peer@example.com', FIRST]]));
  const publishing = publisher.flush();
  await entered.promise;
  await cacheSessionGeneration.transition(async () => {});
  state.resolve({ kind: 'missing' });
  await expect(publishing).rejects.toBeInstanceOf(ContactContextCanceled);
  expect(cache.update).not.toHaveBeenCalled();
  publisher.dispose();
});

it('keeps a newer update to an in-flight dirty ID until its own ack', async () => {
  const cache = cachePort();
  const publisher = new ContactContextPublisher(cache, SCOPE, () => true);
  publisher.replace(new Map([['macro|peer@example.com', FIRST]]));
  await publisher.flush();
  const entered = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  const apply = cache.update.getMockImplementation()!;
  cache.update.mockImplementationOnce(async (update) => {
    entered.resolve();
    await release.promise;
    return apply(update);
  });
  publisher.replace(new Map([['macro|peer@example.com', SECOND]]));
  const writing = publisher.flush();
  await entered.promise;
  publisher.replace(
    new Map([['macro|peer@example.com', { ...SECOND, secondaryInbox: true }]])
  );
  expect(publisher.pendingCount).toBe(1);
  release.resolve();
  await writing;
  expect(cache.rows.get('macro|peer@example.com')?.facts.secondaryInbox).toBe(
    true
  );
  expect(publisher.pendingCount).toBe(0);
});

it('caps queued dirty IDs and replaces an overflowing in-flight snapshot before publication', async () => {
  const cache = cachePort();
  const publisher = new ContactContextPublisher(cache, SCOPE, () => true);
  const entered = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  const apply = cache.update.getMockImplementation()!;
  cache.update.mockImplementationOnce(async (update) => {
    entered.resolve();
    await release.promise;
    return apply(update);
  });
  publisher.replace(new Map([['macro|old@example.com', FIRST]]));
  const publishing = publisher.flush();
  await entered.promise;
  const replacement = new Map<string, PersonFacts>();
  for (let i = 0; i < 1002; i++)
    replacement.set(`macro|next${i}@example.com`, SECOND);
  publisher.replace(replacement);
  expect(publisher.pendingCount).toBeLessThanOrEqual(500);
  release.resolve();
  await publishing;
  expect(
    cache.writes.filter((write) => write.action.kind === 'commit')
  ).toHaveLength(1);
  const published = cache.state();
  if (published.kind !== 'ready') throw new Error('Expected publication');
  expect(
    [...cache.rows.values()].filter((row) => row.epoch === published.epoch)
  ).toHaveLength(1002);
});

it('starts a fresh epoch after an uncertain write rather than replaying stale batches', async () => {
  const cache = cachePort();
  const publisher = new ContactContextPublisher(cache, SCOPE, () => true);
  publisher.replace(new Map([['macro|old@example.com', FIRST]]));
  await publisher.flush();
  const original = cache.state();
  const apply = cache.update.getMockImplementation()!;
  cache.update.mockImplementationOnce(async (update) => {
    await apply(update);
    throw new Error('lost ack');
  });
  publisher.replace(new Map([['macro|old@example.com', SECOND]]));
  await expect(publisher.flush()).rejects.toThrow('lost ack');
  publisher.replace(new Map([['macro|new@example.com', FIRST]]));
  await publisher.flush();
  const published = cache.state();
  expect(published).not.toEqual(original);
  if (published.kind !== 'ready') throw new Error('Expected publication');
  expect(cache.rows.get('macro|old@example.com')?.epoch).not.toBe(
    published.epoch
  );
  expect(cache.rows.get('macro|new@example.com')?.epoch).toBe(published.epoch);
});

it('does not commit after disposal or an account fence fails while a write is pending', async () => {
  const cache = cachePort();
  let current = true;
  const publisher = new ContactContextPublisher(cache, SCOPE, () => current);
  const entered = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  const apply = cache.update.getMockImplementation()!;
  cache.update.mockImplementationOnce(async (update) => {
    entered.resolve();
    await release.promise;
    return apply(update);
  });
  publisher.replace(new Map([['macro|peer@example.com', FIRST]]));
  const writing = publisher.flush();
  const rejected = expect(writing).rejects.toBeInstanceOf(
    ContactContextCanceled
  );
  await entered.promise;
  current = false;
  publisher.dispose();
  release.resolve();
  await rejected;
  expect(cache.writes.map((write) => write.action.kind)).toEqual(['begin']);
});

it('treats missing inputs as waiting, known empty inputs as a snapshot, and unsupported as terminal', async () => {
  const cache = cachePort();
  const publisher = new ContactContextPublisher(cache, SCOPE, () => true);
  expect(await publisher.flush()).toBe('waiting');
  expect(cache.context).not.toHaveBeenCalled();
  publisher.replace(new Map());
  expect(await publisher.flush()).toBe('ready');
  expect(cache.writes.map((write) => write.action.kind)).toEqual([
    'begin',
    'commit',
  ]);
  const unsupported = {
    context: vi.fn(async () => ({ kind: 'unsupported' as const })),
    update: vi.fn(),
  };
  const old = new ContactContextPublisher(unsupported, SCOPE, () => true);
  old.replace(new Map());
  expect(await old.flush()).toBe('unsupported');
  old.replace(new Map([['macro|peer@example.com', FIRST]]));
  expect(await old.flush()).toBe('unsupported');
  expect(unsupported.context).toHaveBeenCalledOnce();
  expect(unsupported.update).not.toHaveBeenCalled();
});

it('probes host policy after initial commit and sends policy-9 frecency facts only to policy >= 9 hosts', async () => {
  const withFrecency: PersonFacts = {
    ...EMPTY_PERSON_FACTS,
    lastInteractionMs: 10,
    macroFrecencyMs: 10,
    emailFrecencyMs: 1_796_000_000_000,
  };
  const nextFrecency: PersonFacts = {
    ...withFrecency,
    macroFrecencyMs: 20,
    emailFrecencyMs: 1_796_500_000_000,
  };

  // Policy 9 host: initial snapshot omits macroFrecencyMs and emailFrecencyMs,
  // probe discovers 9, and a follow-up patch immediately publishes both.
  const host9 = {
    ...cachePort(),
    search: vi.fn(async () => ({
      kind: 'page' as const,
      policyVersion: 9,
      people: [],
      truncated: false,
      nextCursor: null,
    })),
  };
  const pub9 = new ContactContextPublisher(host9, SCOPE, () => true);
  pub9.replace(new Map([['macro|freq@example.com', withFrecency]]));
  expect(await pub9.flush()).toBe('ready');
  expect(host9.search).toHaveBeenCalledOnce();
  const patches9 = host9.writes
    .filter((w) => w.action.kind === 'patch')
    .flatMap((w) => (w.action.kind === 'patch' ? w.action.updates : []));
  expect('emailFrecencyMs' in patches9[0].facts).toBe(false);
  expect('macroFrecencyMs' in patches9[0].facts).toBe(false);
  expect(patches9[1].facts.macroFrecencyMs).toBe(10);
  expect(patches9[1].facts.emailFrecencyMs).toBe(1_796_000_000_000);
  // Subsequent patch sends both fields directly with no extra probe.
  host9.writes.length = 0;
  pub9.replace(new Map([['macro|freq@example.com', nextFrecency]]));
  expect(await pub9.flush()).toBe('ready');
  expect(host9.search).toHaveBeenCalledOnce();
  expect(host9.writes).toHaveLength(1);
  expect(
    host9.writes[0].action.kind === 'patch' &&
      host9.writes[0].action.updates[0].facts
  ).toMatchObject({
    macroFrecencyMs: 20,
    emailFrecencyMs: 1_796_500_000_000,
  });

  // A policy 9 fact write is one an installed native app cannot read.
  expect(() => readByNativeHost(8, 'update', host9.writes[0])).toThrow(
    'macroFrecencyMs'
  );

  // Installed native hosts (policy 5-8) only ever receive writes they read.
  for (const policy of NATIVE_LEGACY_POLICIES) {
    const port = cachePort();
    const legacy = {
      ...port,
      update: vi.fn(async (update: PeopleContextUpdate) => {
        readByNativeHost(policy, 'update', update);
        return port.update(update);
      }),
      search: vi.fn(async (request: PeopleSearch) => {
        readByNativeHost(policy, 'search', request);
        return {
          kind: 'page' as const,
          policyVersion: policy,
          people: [],
          truncated: false,
          nextCursor: null,
        };
      }),
    };
    const publisher = new ContactContextPublisher(legacy, SCOPE, () => true);
    publisher.replace(new Map([['macro|freq@example.com', withFrecency]]));
    expect(await publisher.flush()).toBe('ready');
    expect(legacy.search).toHaveBeenCalledOnce();
    expect(port.rows.get('macro|freq@example.com')?.facts).toEqual({
      lastInteractionMs: 10,
      directMessage: EMPTY_PERSON_FACTS.directMessage,
      secondaryInbox: false,
    });
    port.writes.length = 0;
    publisher.replace(
      new Map([
        [
          'macro|freq@example.com',
          {
            ...withFrecency,
            macroFrecencyMs: 99,
            emailFrecencyMs: 1_797_000_000_000,
          },
        ],
      ])
    );
    expect(await publisher.flush()).toBe('ready');
    // Policy-9-only fact changes on an older host produce zero redundant writes.
    expect(port.writes).toHaveLength(0);
  }
});

it('repairs early snapshot rows when policy 9 is discovered mid-snapshot', async () => {
  const base = cachePort();
  const host = {
    ...base,
    update: vi.fn(async (update) => {
      const rev = await base.update(update);
      // Simulate a concurrent people.search recording policy 9 while the
      // snapshot is in flight (after early rows were serialized without scores).
      if (update.action.kind === 'patch') recordPeoplePolicy(host, 9);
      return rev;
    }),
    search: vi.fn(async () => ({
      kind: 'page' as const,
      policyVersion: 9,
      people: [],
      truncated: false,
      nextCursor: null,
    })),
  };
  const pub = new ContactContextPublisher(host, SCOPE, () => true);
  pub.replace(
    new Map([
      [
        'macro|freq@example.com',
        { ...EMPTY_PERSON_FACTS, emailFrecencyMs: 1_796_000_000_000 },
      ],
    ])
  );
  expect(await pub.flush()).toBe('ready');
  // Policy was already discovered mid-snapshot so no redundant probe is needed.
  expect(host.search).not.toHaveBeenCalled();
  // Follow-up patch after commit delivers the omitted emailFrecencyMs.
  const patches = host.writes.flatMap((w) =>
    w.action.kind === 'patch' ? w.action.updates : []
  );
  expect(patches.at(-1)?.facts.emailFrecencyMs).toBe(1_796_000_000_000);
});

it('retains omitted emailFrecencyMs repair across a failed policy probe and retries on recovery', async () => {
  const withEmail: PersonFacts = {
    ...EMPTY_PERSON_FACTS,
    emailFrecencyMs: 1_796_000_000_000,
  };
  let probeAttempt = 0;
  const host = {
    ...cachePort(),
    search: vi.fn(async () => {
      probeAttempt++;
      if (probeAttempt === 1) throw new Error('temporary probe failure');
      return {
        kind: 'page' as const,
        policyVersion: 9,
        people: [],
        truncated: false,
        nextCursor: null,
      };
    }),
  };
  const pub = new ContactContextPublisher(host, SCOPE, () => true);
  pub.replace(new Map([['macro|freq@example.com', withEmail]]));
  expect(await pub.flush()).toBe('ready');
  // First probe failed; repair remains pending while rows were committed stripped.
  expect(pub.needsPolicyRepair).toBe(true);
  expect(host.search).toHaveBeenCalledTimes(1);
  const initialPatches = host.writes.flatMap((w) =>
    w.action.kind === 'patch' ? w.action.updates : []
  );
  expect(initialPatches).toHaveLength(1);
  expect('emailFrecencyMs' in initialPatches[0].facts).toBe(false);

  // Subsequent flush with no new dirty rows retries discovery and repairs scores.
  host.writes.length = 0;
  expect(await pub.flush()).toBe('ready');
  expect(pub.needsPolicyRepair).toBe(false);
  expect(host.search).toHaveBeenCalledTimes(2);
  const repairPatches = host.writes.flatMap((w) =>
    w.action.kind === 'patch' ? w.action.updates : []
  );
  expect(repairPatches).toHaveLength(1);
  expect(repairPatches[0].facts.emailFrecencyMs).toBe(1_796_000_000_000);

  // Confirmed policy-8 host clears repair obligation on retry without writing scores.
  let probe8 = 0;
  const host8 = {
    ...cachePort(),
    search: vi.fn(async () => {
      probe8++;
      if (probe8 === 1) return { kind: 'contextPending' as const };
      return {
        kind: 'page' as const,
        policyVersion: 8,
        people: [],
        truncated: false,
        nextCursor: null,
      };
    }),
  };
  const pub8 = new ContactContextPublisher(host8, SCOPE, () => true);
  pub8.replace(new Map([['macro|freq@example.com', withEmail]]));
  expect(await pub8.flush()).toBe('ready');
  expect(pub8.needsPolicyRepair).toBe(true);
  host8.writes.length = 0;
  expect(await pub8.flush()).toBe('ready');
  expect(pub8.needsPolicyRepair).toBe(false);
  expect(host8.writes).toHaveLength(0);
});

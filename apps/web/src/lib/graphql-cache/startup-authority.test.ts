import { expect, it, vi } from 'vitest';
import type { CacheAuthority, CacheAuthorityHost } from './authority';
import { createCacheSession } from './cache-session';
import { initialCacheRetirement } from './generation-mirror';
import { createSessionGeneration } from './session-generation';

const hint: CacheAuthority = {
  identity: 'profile',
  account: 'viewer',
  generation: '00000000-0000-4000-8000-000000000001',
  policy: '00000000-0000-4000-8000-000000000002:allowed',
  ready: true,
};

function startup(mirror: CacheAuthority | undefined, current: CacheAuthority) {
  const generation = createSessionGeneration(mirror?.generation);
  const cleanup = vi.fn(async () => {});
  const retire = vi.fn((next: string) => generation.transition(cleanup, next));
  const owner: CacheAuthorityHost = {
    current: async () => current,
    snapshot: () => current,
    onChanged: () => () => {},
  };
  const initialize = vi.fn((next: string) => generation.initialize(next));
  const session = createCacheSession({
    initialize,
    restore: (next) => initialCacheRetirement(mirror, next),
    retire,
  });
  session.setHost(owner);
  session.setSession('viewer');
  const captured = generation.capture();
  return { session, generation, cleanup, retire, initialize, captured };
}

it('keeps what a page loaded across a same-account stale hint without retirement', async () => {
  const current = { ...hint, generation: crypto.randomUUID() };
  const state = startup(hint, current);
  const changed = vi.fn();
  state.generation.onChanged(changed);
  await state.session.initialize();
  expect(state.generation.isCurrent(state.captured)).toBe(true);
  expect(state.retire).not.toHaveBeenCalled();
  expect(changed).not.toHaveBeenCalled();
  expect(state.generation.capture()).toBe(current.generation);
  // A decoded in-memory result cannot borrow the newly learned write stamp.
  expect(state.captured).toBe(hint.generation);
  expect(state.captured).not.toBe(current.generation);
});

it.each([
  {
    name: 'denied policy',
    mirror: hint,
    current: { ...hint, policy: '00000000-0000-4000-8000-000000000002:denied' },
  },
  {
    name: 'different team',
    mirror: hint,
    current: {
      ...hint,
      policy: '00000000-0000-4000-8000-000000000003:allowed',
    },
  },
  {
    name: 'unfinished owner cleanup',
    mirror: undefined,
    current: { ...hint, ready: false },
  },
])(
  'retires nothing on the first baseline with a $name',
  async ({ mirror, current }) => {
    const owner = { ...current, generation: crypto.randomUUID() };
    const state = startup(mirror, owner);
    const changed = vi.fn();
    state.generation.onChanged(changed);
    await state.session.initialize();
    expect(state.retire).not.toHaveBeenCalled();
    expect(changed).not.toHaveBeenCalled();
    expect(state.generation.isCurrent(state.captured)).toBe(true);
  }
);

it.each([
  {
    name: 'different mirrored account',
    mirror: { ...hint, account: 'previous-viewer' },
    current: hint,
  },
  {
    name: 'different owner account',
    mirror: hint,
    current: { ...hint, account: 'previous-viewer' },
  },
])(
  'retires what the page loaded on the first baseline with a $name',
  async ({ mirror, current }) => {
    const owner = { ...current, generation: crypto.randomUUID() };
    const state = startup(mirror, owner);
    await state.session.initialize();
    await Promise.all(state.retire.mock.results.map((result) => result.value));
    expect(state.retire).toHaveBeenCalledExactlyOnceWith(expect.any(String));
    expect(state.cleanup).toHaveBeenCalledOnce();
    expect(state.generation.isCurrent(state.captured)).toBe(false);
  }
);

it.each([
  { name: 'ready allowed owner', owner: hint },
  {
    name: 'bound legacy owner',
    owner: { ...hint, policy: null, ready: false },
  },
  {
    name: 'new unbound owner',
    owner: { ...hint, account: null, policy: null, ready: false },
  },
])(
  'keeps visible responses during missing-mirror recovery for $name',
  async ({ owner }) => {
    const state = startup(undefined, owner);
    const changed = vi.fn();
    state.generation.onChanged(changed);

    await state.session.initialize();

    expect(state.generation.isCurrent(state.captured)).toBe(true);
    expect(state.retire).not.toHaveBeenCalled();
    expect(changed).not.toHaveBeenCalled();
    expect(state.initialize).toHaveBeenCalledExactlyOnceWith(owner.generation);
    expect(state.generation.capture()).toBe(owner.generation);
    // The response can stay visible, but its original unknown write stamp cannot
    // be admitted by an owner that now exposes its real generation.
    expect(state.captured).not.toBe(owner.generation);
  }
);

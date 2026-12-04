import { spanRing } from '@macro-inc/muppet/utilities/telemetry';
import { roles } from '../behavior/agent/roles.ts';
import { passthrough } from '../behavior/agent/trace.ts';
import { config as makeConfig } from '../behavior/context/config.ts';
import { memoryCredentials } from '../behavior/context/credentials.ts';
import { unrecorded } from '../behavior/context/effects.ts';
import type { Base } from '../behavior/context/index.ts';
import { log as makeLog } from '../behavior/context/log.ts';
import type { Settings } from '../behavior/context/settings.ts';
import { state as makeState } from '../behavior/context/state.ts';
import { watchedRing } from '../behavior/context/telemetry.ts';
import { MacroUserId } from '../behavior/context/user-id.ts';
import { type FixedClock, fixedClock } from './clock.ts';
import { type MemoryDisk, memoryDisk } from './disk.ts';
import { type FakeShell, fakeShell } from './shell.ts';

export const join = (...parts: readonly string[]): string => parts.join('/');

/** Where the fake agent's repository is. */
export const root = '/agent';

/** Settings for a fake agent; any of them can be overridden. */
export const settings = (over: Partial<Settings> = {}): Settings => ({
  owner: MacroUserId.parse('macro|owner@example.com'),
  me: MacroUserId.parse('macro|agent@example.com'),
  name: 'Sam Rivera',
  email: 'sam@example.com',
  timeZone: 'UTC',
  ...over,
});

/** What a test gets besides the context: the fakes behind it, to seed and inspect. */
export type FakeContext = Base & {
  readonly disk: MemoryDisk;
  readonly files: MemoryDisk;
  readonly clock: FixedClock;
  readonly shell: FakeShell;
};

/**
 * The agent's whole context, in memory: a disk, a clock that moves when told
 * to, a shell that runs nothing, credentials, the real paths and settings of
 * an agent whose repository is `/agent`. Nothing reaches the network or the
 * real disk. A capability takes the part it needs (`Pick<Base, ...>`), so this
 * satisfies any of them; pass overrides for the parts a test wants to control.
 *
 * Macro is not faked here: `macro()` throws, saying the test didn't expect it,
 * until a test gives its own.
 */
export const fakeContext = (
  over: Partial<FakeContext> & { readonly start?: string } = {}
): FakeContext => {
  const { start = '2026-12-01T10:00:00Z', ...parts } = over;
  const clock = fixedClock(start);
  const disk = memoryDisk({}, clock);
  const shell = fakeShell();
  const configuration = makeConfig({
    root,
    behavior: join(root, 'behavior'),
    home: '/home/agent',
    join,
    settings: settings(),
    roles: roles(undefined, 'config/models.json'),
  });
  const unexpected = (what: string) => async (): Promise<never> => {
    throw new Error(`this test didn't expect the context's ${what}`);
  };
  return {
    config: configuration,
    authority: {
      owner: () => configuration.owner,
      refresh: async () => undefined,
    },
    state: makeState({ root, join }),
    files: disk,
    credentials: memoryCredentials(),
    log: makeLog({ directory: join(root, 'state/log'), join, disk, clock }),
    join,
    macro: unexpected('Macro'),
    environment: async () => ({}),
    relay: unexpected('relay'),
    relayed: async () => ({}),
    trace: passthrough,
    ring: watchedRing(spanRing({ clock }), () => undefined),
    effects: unrecorded,
    sandbox: [],
    browserEndpoint: 'http://127.0.0.1:9222',
    side: { kind: 'script' },
    disk,
    clock,
    shell,
    ...parts,
  };
};

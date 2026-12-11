import {
  createLocalClient,
  type Json,
  registerDevtoolsSource,
} from '@app/lib/devtools';
import { expect, it } from 'vitest';
import type { FlagRow } from '../core/flags';
import { offeredControls, type QuickSource } from './registry';

/** What the sources offer on a page whose sources have these snapshots. */
async function offeredFor(
  snapshots: Record<string, () => Json>,
  sources?: QuickSource[]
) {
  const unregister = Object.entries(snapshots).map(([id, snapshot]) =>
    registerDevtoolsSource({ id, title: id, snapshot })
  );
  const offered = await offeredControls(createLocalClient(), sources);
  for (const remove of unregister) remove();
  return offered;
}

const flag = (id: string, row: Partial<FlagRow>): FlagRow => ({
  id,
  kind: 'remote',
  value: false,
  origin: 'declared',
  overridable: true,
  ...row,
});

const flagPig =
  (flags: FlagRow[], unsaved = false) =>
  () => ({
    source: 'flagpig',
    writable: true,
    unsaved,
    flags,
  });

const capture = (recording: boolean) => () => ({
  recording,
  seconds: 0,
  events: 0,
  bytes: 0,
});

it('offers each source its controls, under ids that name the source', async () => {
  const reset: QuickSource['controls'] = (snapshot) => [
    {
      id: 'reset',
      label: `Reset ${JSON.stringify(snapshot)}`,
      action: 'reset',
    },
  ];
  const sources = ['counter', 'broken', 'absent'].map((source) => ({
    source,
    order: 1,
    controls: reset,
  }));
  const snapshots = {
    counter: () => 3,
    broken: () => {
      throw new Error('no snapshot today');
    },
  };

  expect(await offeredFor(snapshots, sources)).toEqual([
    {
      id: 'counter:reset',
      source: 'counter',
      label: 'Reset 3',
      action: 'reset',
    },
    {
      id: 'broken:reset',
      source: 'broken',
      label: 'Reset null',
      action: 'reset',
    },
    {
      id: 'absent:reset',
      source: 'absent',
      label: 'Reset null',
      action: 'reset',
    },
  ]);
});

it('offers a toggle for each flag flagPig can override, and the save', async () => {
  const flags = [
    flag('enable-on', { value: true }),
    flag('enable-flipped', { value: true, origin: 'override', saved: null }),
    flag('ENABLE_ENV', { kind: 'env', origin: 'env', overridable: false }),
  ];

  const offered = await offeredFor({ flags: flagPig(flags, true) });

  expect(offered).toMatchObject([
    {
      id: 'flags:enable-on',
      on: true,
      args: { id: 'enable-on', value: false },
    },
    { id: 'flags:enable-flipped', on: true, action: 'setOverride' },
    { id: 'flags:save', action: 'save', always: true },
  ]);
  expect(offered).toHaveLength(3);
});

it('shows the save on its own only while overrides are unsaved', async () => {
  const offered = await offeredFor({
    flags: flagPig([flag('enable-on', { value: true })]),
  });

  expect(offered.at(-1)).toMatchObject({ id: 'flags:save', always: false });
});

it('offers no flag controls without a flagPig to change', async () => {
  const flags = [flag('enable-on', { origin: 'posthog', overridable: false })];
  const posthog = () => ({
    source: 'posthog',
    writable: false,
    unsaved: false,
    flags,
  });

  expect(await offeredFor({ flags: posthog })).toEqual([]);
});

it('offers Record by default, and on its own while the page records', async () => {
  const [stopped] = await offeredFor({ capture: capture(false) });
  const [recording] = await offeredFor({ capture: capture(true) });

  expect(stopped).toMatchObject({
    id: 'capture:recording',
    on: false,
    args: true,
    default: true,
    always: false,
  });
  expect(recording).toMatchObject({ on: true, args: false, always: true });
});

it('offers nothing for a snapshot that does not parse', async () => {
  const snapshots = { flags: () => ({ flags: 'none' }), capture: () => null };

  expect(await offeredFor(snapshots)).toEqual([]);
});

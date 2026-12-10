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
  origin: 'posthog',
  overridable: true,
  ...row,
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

it('offers a toggle for each flag that takes an override, on as it will be after a reload', async () => {
  const flags = [
    flag('enable-on', { value: true }),
    flag('enable-waiting', { value: false, stored: true }),
    flag('enable-gate', { value: true, overridable: false }),
  ];

  const offered = await offeredFor({ flags: () => ({ flags }) });

  expect(offered).toMatchObject([
    {
      id: 'flags:enable-on',
      on: true,
      args: { id: 'enable-on', value: false },
    },
    { id: 'flags:enable-waiting', on: true, action: 'setOverride' },
    { id: 'flags:reload', action: 'reload', always: true },
  ]);
  expect(offered).toHaveLength(3);
});

it('shows the reload on its own only while an override waits', async () => {
  const flags = [flag('enable-on', { value: true })];

  const offered = await offeredFor({ flags: () => ({ flags }) });

  expect(offered.at(-1)).toMatchObject({ id: 'flags:reload', always: false });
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

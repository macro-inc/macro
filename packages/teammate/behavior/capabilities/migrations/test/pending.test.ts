import { expect, test } from 'bun:test';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { type Available, check, type Notes, pendingNow } from '../pending.ts';

const hour = 60 * 60_000;
const day = 24 * hour;

const manifest = (number: number, askOwner: boolean, state = ''): string => `---
number: ${number}
title: Migration ${number}
why: The runtime reads the new shape.
owner_message: May I change ${number}?
touches: [config/screen.json]
ask_owner: ${askOwner}
reversible: true
${state}---
`;

const folder = (number: number): string => String(number).padStart(2, '0');

/** A runtime carrying migrations, a brain, and the area's state, on a clock you move. */
const setup = (
  catalog: readonly { readonly number: number; readonly askOwner: boolean }[]
) => {
  const disk = memoryDisk(
    Object.fromEntries(
      catalog.map(({ number, askOwner }) => [
        `/runtime/.migrations/${folder(number)}/MIGRATION.md`,
        manifest(number, askOwner),
      ])
    )
  );
  const clock = fixedClock('2026-12-02T10:00:00Z');
  const raised: Available[] = [];
  const context = {
    disk,
    join,
    clock,
    migrations: {
      catalog: '/runtime/.migrations',
      directory: '/agent/.migrations',
      notes: '/agent/state/memory/migrations/pending.json',
      raise: (available: Available) => {
        raised.push(available);
      },
    },
  };
  const notes = (): Notes =>
    JSON.parse(disk.files.get(context.migrations.notes) ?? '{}');
  return { disk, clock, raised, context, notes };
};

test('pending is what the runtime carries and the brain has no answer for; a staged copy is still pending', async () => {
  const { disk, context } = setup([
    { number: 1, askOwner: true },
    { number: 2, askOwner: true },
    { number: 3, askOwner: false },
  ]);
  disk.files.set(
    '/agent/.migrations/01/MIGRATION.md',
    manifest(
      1,
      true,
      'status: failed\ndecided_at: 2026-12-01T10:00:00Z\ndecided_by: agent\nreason: x\ncommit: null\n'
    )
  );
  disk.files.set('/agent/.migrations/02/MIGRATION.md', manifest(2, true));

  expect(await pendingNow(context)).toEqual([
    {
      number: 2,
      title: 'Migration 2',
      why: 'The runtime reads the new shape.',
      ownerMessage: 'May I change 2?',
      askOwner: true,
      touches: ['config/screen.json'],
      reversible: true,
      path: '/runtime/.migrations/02',
      askOwnerNow: true,
    },
    {
      number: 3,
      title: 'Migration 3',
      why: 'The runtime reads the new shape.',
      ownerMessage: 'May I change 3?',
      askOwner: false,
      touches: ['config/screen.json'],
      reversible: true,
      path: '/runtime/.migrations/03',
      askOwnerNow: false,
    },
  ]);
});

test('the owner is asked once a week at most, and the daily check stays quiet in between', async () => {
  const { clock, raised, context, notes } = setup([
    { number: 1, askOwner: true },
  ]);

  expect(await check(context)).toMatchObject({
    pending: [{ number: 1, askOwnerNow: true }],
  });
  expect(notes()).toEqual({
    '1': {
      raisedAt: '2026-12-02T10:00:00Z',
      askedOwnerAt: '2026-12-02T10:00:00Z',
    },
  });

  // A restart an hour later, and the next six daily checks: nothing is due.
  clock.advance(hour);
  expect(await check(context)).toBeUndefined();
  for (let days = 1; days < 7; days++) {
    clock.advance(day);
    expect(await check(context)).toBeUndefined();
  }

  // A week after asking: asked again.
  clock.advance(day);
  expect(await check(context)).toMatchObject({
    pending: [
      {
        number: 1,
        askOwnerNow: true,
        askedOwnerAt: '2026-12-02T10:00:00Z',
      },
    ],
  });
  expect(raised).toHaveLength(2);
});

test('one the agent decides itself is raised once a day, with the asked ones beside it not asked again', async () => {
  const { clock, raised, context } = setup([
    { number: 1, askOwner: true },
    { number: 2, askOwner: false },
  ]);

  await check(context);
  clock.advance(hour);
  expect(await check(context)).toBeUndefined();
  clock.advance(day);
  expect(await check(context)).toMatchObject({
    pending: [
      { number: 1, askOwnerNow: false, askedOwnerAt: '2026-12-02T10:00:00Z' },
      { number: 2, askOwnerNow: false },
    ],
  });
  expect(raised).toHaveLength(2);
});

test('nothing pending raises nothing', async () => {
  const { disk, raised, context } = setup([{ number: 1, askOwner: false }]);
  disk.files.set(
    '/agent/.migrations/01/MIGRATION.md',
    manifest(
      1,
      false,
      'status: declined\ndecided_at: 2026-12-01T10:00:00Z\ndecided_by: agent\nreason: no\ncommit: null\n'
    )
  );
  expect(await check(context)).toBeUndefined();
  expect(raised).toEqual([]);
});

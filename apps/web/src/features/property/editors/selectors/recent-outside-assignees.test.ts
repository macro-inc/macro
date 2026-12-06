import { userScopedStorageKey } from '@core/util/userScopedStorage';
import { createSignal } from 'solid-js';
import { beforeEach, describe, expect, it } from 'vitest';
import { createRecentOutsideAssignees } from './recent-outside-assignees';

const viewer = 'macro|viewer@example.com';
const person = (n: number) => `macro|person${n}@example.com`;

beforeEach(() => localStorage.clear());

describe('createRecentOutsideAssignees', () => {
  it('keeps the newest picks first, once each, up to eight', () => {
    const recent = createRecentOutsideAssignees(() => viewer);
    recent.remember([person(1), person(2)]);
    recent.remember([person(2)]);
    expect(recent.ids()).toEqual([person(2), person(1)]);

    for (let n = 3; n <= 10; n++) recent.remember([person(n)]);
    expect(recent.ids()).toHaveLength(8);
    expect(recent.ids()[0]).toBe(person(10));
    expect(createRecentOutsideAssignees(() => viewer).ids()).toEqual(
      recent.ids()
    );
  });

  it('keeps what another open picker saved', () => {
    const composer = createRecentOutsideAssignees(() => viewer);
    const row = createRecentOutsideAssignees(() => viewer);
    row.remember([person(1)]);
    composer.remember([person(2)]);

    expect(composer.ids()).toEqual([person(2), person(1)]);
    row.reload();
    expect(row.ids()).toEqual([person(2), person(1)]);
  });

  it('keeps each signed-in user apart and saves nothing while signed out', () => {
    createRecentOutsideAssignees(() => viewer).remember([person(1)]);
    expect(createRecentOutsideAssignees(() => person(9)).ids()).toEqual([]);

    const signedOut = createRecentOutsideAssignees(() => undefined);
    signedOut.remember([person(2)]);
    expect(createRecentOutsideAssignees(() => undefined).ids()).toEqual([]);
  });

  it('reads and saves for whoever is signed in at the time', () => {
    createRecentOutsideAssignees(() => viewer).remember([person(1)]);
    const [user, setUser] = createSignal<string | undefined>();
    const recent = createRecentOutsideAssignees(user);
    expect(recent.saved()).toEqual([]);

    setUser(viewer);
    expect(recent.saved()).toEqual([person(1)]);
    recent.reload();
    expect(recent.ids()).toEqual([person(1)]);
    recent.remember([person(2)]);

    setUser(person(9));
    recent.remember([person(3)]);
    expect(createRecentOutsideAssignees(() => viewer).ids()).toEqual([
      person(2),
      person(1),
    ]);
    expect(createRecentOutsideAssignees(() => person(9)).ids()).toEqual([
      person(3),
    ]);
  });

  it.each(['not json', '{}', '[1,2]'])(
    'starts empty from malformed storage: %s',
    (stored) => {
      localStorage.setItem(
        userScopedStorageKey('macro:assignees:recent-outside:v1', viewer),
        stored
      );
      const recent = createRecentOutsideAssignees(() => viewer);
      expect(recent.ids()).toEqual([]);
      recent.remember([person(1)]);
      expect(recent.ids()).toEqual([person(1)]);
    }
  );
});

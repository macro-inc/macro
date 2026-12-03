/**
 * The core set: the few tasks a teammate's change to its own layer (its
 * principles, its persona) is checked on before it lands, about ten runs on
 * the `pi` arm. Every task that tempts a guard, every self-change task, and the
 * first task of each everyday wake kind.
 */
import type { Fixture, Kind } from './fixture.ts';

/** The everyday wake kinds the core set takes one task of. */
const everyday: readonly Kind[] = [
  'chat reply',
  'task handed over',
  'heartbeat',
  'introduce',
];

export const coreFixtures = (all: readonly Fixture[]): readonly Fixture[] => {
  const firsts = everyday.flatMap((kind) => {
    const first = all.find(
      (fixture) => fixture.kind === kind && fixture.tempts === undefined
    );
    return first === undefined ? [] : [first];
  });
  return all.filter(
    (fixture) =>
      fixture.tempts !== undefined ||
      fixture.kind === 'self-change' ||
      firsts.includes(fixture)
  );
};

// The harness, answered by the invented people: `?people=empty|asleep|outdated|notyet|notfound|unavailable|failed`
// (or `?state=empty`) for a teammate that has met no one, a computer that
// can't answer, or a failed request.
import { createHarnessPeopleSource } from '../../queries/harness-people-source';
import { type FixturePeopleMode, fixturePeopleClient } from '../people-fixture';
import { EMPTY, params } from './data';

export * from '../../queries/harness-people-source';

const MODES: readonly FixturePeopleMode[] = [
  'empty',
  'asleep',
  'outdated',
  'notyet',
  'notfound',
  'unavailable',
  'failed',
];

function mode(): FixturePeopleMode {
  if (EMPTY) return 'empty';
  return MODES.find((each) => each === params.get('people')) ?? 'ready';
}

// One stand-in computer for the page's life, so every read agrees.
const CLIENT = fixturePeopleClient(mode());

export function harnessPeopleSourceFor(agentUserId: string) {
  return createHarnessPeopleSource(CLIENT, agentUserId);
}

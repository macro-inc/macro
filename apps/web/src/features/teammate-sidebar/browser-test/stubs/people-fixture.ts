// `?people=empty` (or `?state=empty`): a teammate that hasn't met anyone.
import {
  type FixturePeopleOptions,
  fixturePeopleSourceFor as realSourceFor,
} from '../../queries/people-fixture';
import { EMPTY, params } from './data';

export * from '../../queries/people-fixture';

export function fixturePeopleSourceFor(
  agentId: string,
  options?: FixturePeopleOptions
) {
  return realSourceFor(agentId, {
    ...options,
    empty: EMPTY || params.get('people') === 'empty',
  });
}

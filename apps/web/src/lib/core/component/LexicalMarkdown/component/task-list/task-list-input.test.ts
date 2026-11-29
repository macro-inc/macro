import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import { expect, it } from 'vitest';
import { taskListSoupInput } from './task-list-input';

it.each([1, 100, 200])(
  'sends the first page and input key a checklist of %i tasks sent before',
  (n) => {
    expect(firstPageRecord(taskListSoupInput(recordedIds('15', n)))).toEqual(
      recordedFirstPage(`task-list-controls.${n}`)
    );
  }
);

it('matches nothing for a checklist with no tasks', () => {
  expect(taskListSoupInput([]).filters?.documentFilter).toEqual({
    literal: { id: '00000000-0000-0000-0000-000000000000' },
  });
});

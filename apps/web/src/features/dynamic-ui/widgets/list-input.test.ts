import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { expect, it } from 'vitest';
import { listSoupInput } from './list-input';
import { listInputCases } from './list-input-cases.fixtures';

it.each(Object.entries(listInputCases()))(
  '%s sends the first page and input key it sent before',
  (name, { query, groupBy }) => {
    expect(firstPageRecord(listSoupInput(query, groupBy))).toEqual(
      recordedFirstPage(name)
    );
  }
);

it('compiles task category intent from the owning catalog snapshot', () => {
  const input = listSoupInput(
    {
      include: { subType: ['task'] },
      taskStatusCategories: { include: ['completed'] },
    },
    undefined,
    new Map([['custom-finished', 'completed']])
  );
  expect(JSON.stringify(input)).toContain('custom-finished');
  expect(JSON.stringify(input)).toContain(SYSTEM_PROPERTY_IDS.STATUS);
});

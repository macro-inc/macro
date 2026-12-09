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

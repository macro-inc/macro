import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { expect, it } from 'vitest';
import { reviewsInputCases } from './reviews-input-cases.fixtures';
import { reviewsSoupInput } from './use-reviews-query';

it.each(Object.entries(reviewsInputCases()))(
  '%s sends the first page and input key it sent before',
  (name, { sort, filter }) => {
    expect(firstPageRecord(reviewsSoupInput(sort, filter))).toEqual(
      recordedFirstPage(name)
    );
  }
);

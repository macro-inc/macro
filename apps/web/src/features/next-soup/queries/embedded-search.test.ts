import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { expect, it } from 'vitest';
import { searchBrowseCases } from '../core/search-browse-cases.fixtures';
import { embeddedSearchBrowseInput } from './embedded-search';

it.each(Object.entries(searchBrowseCases()))(
  'sends the first page and input key browsing %s sent before',
  (text, operators) => {
    expect(firstPageRecord(embeddedSearchBrowseInput(operators))).toEqual(
      recordedFirstPage(`search.embedded.${text}`)
    );
  }
);

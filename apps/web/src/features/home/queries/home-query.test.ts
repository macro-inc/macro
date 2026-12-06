import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it } from 'vitest';
import { HOME_CASES_NOW, homeInputCases } from './home-input-cases.fixtures';
import {
  buildHomeSoupInput,
  HOME_RECENTS_INPUT,
  type HomeViewContext,
} from './home-query';

describe('buildHomeSoupInput', () => {
  it.each(Object.entries(homeInputCases()))(
    '%s sends the first page and input key it sent before',
    (name, context) => {
      expect(
        firstPageRecord(
          buildHomeSoupInput(context, { now: HOME_CASES_NOW }).initial
        )
      ).toEqual(recordedFirstPage(name));
    }
  );

  it('sorts by notification only when the caller allows it', () => {
    const context: HomeViewContext = {
      tab: 'signal',
      facets: {},
      facetContext: {},
      capabilities: { foreignEntities: true, notifiedSort: true },
      userId: 'macro|viewer@example.com',
    };
    expect(buildHomeSoupInput(context).initial.sortMethod).toBe('NOTIFIED_AT');
    expect(
      buildHomeSoupInput({
        ...context,
        capabilities: { ...context.capabilities, notifiedSort: false },
      }).initial.sortMethod
    ).toBe('UPDATED_AT');
  });
});

describe('HOME_RECENTS_INPUT', () => {
  it('sends the first page and input key the own-touch list sent before', () => {
    expect(firstPageRecord(HOME_RECENTS_INPUT)).toEqual(
      recordedFirstPage('home.recents')
    );
  });
});

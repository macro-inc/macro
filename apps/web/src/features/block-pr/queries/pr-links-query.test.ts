import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import { untranslatableSoupList } from '@queries/soup/graphql/untranslatable';
import { expect, it } from 'vitest';
import { soupEntitiesByIdArgs } from './pr-links-query';

it.each(['df', 'ccf', 'asf'] as const)(
  'reads %s links by id over GraphQL',
  (target) => {
    const args = soupEntitiesByIdArgs(target, ['one', 'two']);
    expect(untranslatableSoupList(args)).toBeUndefined();
    expect(makeGraphqlSoupInput(args)).toMatchObject({
      initial: { limit: 2, expand: true },
    });
  }
);

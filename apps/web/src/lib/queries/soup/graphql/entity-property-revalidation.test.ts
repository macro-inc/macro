// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import {
  changedEntityPropertyKeys,
  type EntityPropertySoupPatch,
  entityPropertyRefKey,
  notifyEntityPropertyEntityChanged,
  notifyEntityPropertySoupUpdates,
  registerEntityPropertySoupReader,
} from './entity-property-revalidation';

function updatedPatch(
  typename:
    | 'GraphqlSoupDocument'
    | 'GraphqlSoupInitiative'
    | 'GraphqlSoupCrmCompany'
    | 'GraphqlSoupCrmContact'
    | 'GraphqlSoupChannel',
  id: string
): EntityPropertySoupPatch {
  return {
    __typename: 'SoupUpdated',
    item: { __typename: typename, id },
  };
}

function deletionPatch(
  graphqlTypeName: string,
  entityId: string
): EntityPropertySoupPatch {
  return {
    __typename: 'GraphqlCacheDeletion',
    graphqlTypeName,
    entityId,
  };
}

describe('entity-property-revalidation', () => {
  it('normalizes document and task entity types to the shared GraphqlSoupDocument key', () => {
    expect(entityPropertyRefKey('DOCUMENT', 'doc-1')).toBe(
      'GraphqlSoupDocument:doc-1'
    );
    expect(entityPropertyRefKey('TASK', 'task-1')).toBe(
      'GraphqlSoupDocument:task-1'
    );
    expect(entityPropertyRefKey('INITIATIVE', 'init-1')).toBe(
      'GraphqlSoupInitiative:init-1'
    );
    expect(entityPropertyRefKey('COMPANY', 'comp-1')).toBe(
      'GraphqlSoupCrmCompany:comp-1'
    );
    expect(entityPropertyRefKey('CONTACT', 'cont-1')).toBe(
      'GraphqlSoupCrmContact:cont-1'
    );
    expect(entityPropertyRefKey('USER', 'user-1')).toBeUndefined();
  });

  it('extracts tracked entity updates and deletions while ignoring unrelated types', () => {
    const keys = changedEntityPropertyKeys([
      updatedPatch('GraphqlSoupDocument', 'doc-1'),
      updatedPatch('GraphqlSoupCrmCompany', 'comp-1'),
      updatedPatch('GraphqlSoupChannel', 'chan-1'),
      deletionPatch('GraphqlSoupDocument', 'doc-2'),
      deletionPatch('GraphqlSoupInitiative', 'init-2'),
      deletionPatch('GraphqlSoupEmailThread', 'thread-1'),
    ]);

    expect([...keys].sort()).toEqual([
      'GraphqlSoupCrmCompany:comp-1',
      'GraphqlSoupDocument:doc-1',
      'GraphqlSoupDocument:doc-2',
      'GraphqlSoupInitiative:init-2',
    ]);
  });

  it('notifies registered readers on soupUpdates and same-tab property writes until unsubscribed', () => {
    const received: string[][] = [];
    const unsubscribe = registerEntityPropertySoupReader((keys) => {
      received.push([...keys].sort());
    });

    notifyEntityPropertySoupUpdates([
      updatedPatch('GraphqlSoupDocument', 'doc-1'),
    ]);
    notifyEntityPropertyEntityChanged('TASK', 'task-7');
    notifyEntityPropertyEntityChanged('USER', 'ignored');
    unsubscribe();
    notifyEntityPropertySoupUpdates([
      updatedPatch('GraphqlSoupDocument', 'doc-2'),
    ]);

    expect(received).toEqual([
      ['GraphqlSoupDocument:doc-1'],
      ['GraphqlSoupDocument:task-7'],
    ]);
  });

  it('keeps notifying remaining readers if one throws', () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const seen: string[] = [];
    const unsub1 = registerEntityPropertySoupReader(() => {
      throw new Error('boom');
    });
    const unsub2 = registerEntityPropertySoupReader((keys) => {
      seen.push(...keys);
    });

    try {
      notifyEntityPropertyEntityChanged('DOCUMENT', 'doc-9');
      expect(seen).toEqual(['GraphqlSoupDocument:doc-9']);
    } finally {
      unsub1();
      unsub2();
      warn.mockRestore();
    }
  });
});

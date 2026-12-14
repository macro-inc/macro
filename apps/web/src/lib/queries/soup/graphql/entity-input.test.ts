import type { GraphqlEntityFilterAst } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it } from 'vitest';
import {
  buildGraphqlCrmContactSoupInput,
  buildGraphqlEntitiesSoupInput,
  buildGraphqlEntitySoupInput,
  buildGraphqlNonEmailEntitySoupInput,
  soupEntityKey,
  soupEntityRefKey,
  soupFiltersForKind,
  soupTagEntityType,
} from './entity-input';

const nil = '00000000-0000-0000-0000-000000000000';

describe('batched entity Soup inputs', () => {
  it('targets exact IDs across types and excludes unrelated branches', () => {
    const input = buildGraphqlEntitiesSoupInput([
      { entityType: 'DOCUMENT', entityId: 'doc-2' },
      { entityType: 'TASK', entityId: 'doc-1' },
      { entityType: 'DOCUMENT', entityId: 'doc-1' },
      { entityType: 'CHANNEL', entityId: 'channel-1' },
      { entityType: 'THREAD', entityId: 'email-1' },
    ]);
    expect(input?.initial?.filters).not.toHaveProperty('initiativeFilter');
    expect(input).toMatchObject({
      initial: {
        limit: 4,
        expand: true,
        emailView: 'ALL',
        filters: {
          documentFilter: {
            or: {
              left: { literal: { id: 'doc-1' } },
              right: { literal: { id: 'doc-2' } },
            },
          },
          channelFilter: { literal: { channelId: 'channel-1' } },
          emailFilter: { tree: { literal: { threadId: 'email-1' } } },
          calendarEventFilter: { literal: { id: nil } },
          channelThreadFilter: { literal: { threadId: nil } },
          chatFilter: { literal: { chatId: nil } },
          projectFilter: { literal: { projectIdSelf: nil } },
          callFilter: { literal: { callId: nil } },
          crmCompanyFilter: { literal: { id: nil } },
          foreignEntityFilter: { literal: { id: nil } },
        },
      },
    });
  });

  it('has deterministic variables and balanced trees for a full batch', () => {
    const entities = Array.from({ length: 50 }, (_, i) => ({
      entityType: 'DOCUMENT' as const,
      entityId: `doc-${i}`,
    }));
    const input = buildGraphqlEntitiesSoupInput(entities);
    expect(input).toEqual(buildGraphqlEntitiesSoupInput(entities.toReversed()));
    const depth = (value: unknown): number =>
      !value || typeof value !== 'object'
        ? 0
        : 1 + Math.max(0, ...Object.values(value).map(depth));
    expect(depth(input)).toBeLessThan(64);
    expect(input?.initial?.limit).toBe(50);
  });

  it('hydrates initiatives by their own identity without selecting folders or tasks', () => {
    expect(
      buildGraphqlEntitySoupInput('INITIATIVE', 'initiative')
    ).toMatchObject({
      initial: {
        filters: {
          initiativeFilter: { literal: { id: 'initiative' } },
          projectFilter: { literal: { projectIdSelf: nil } },
          documentFilter: { literal: { id: nil } },
        },
      },
    });
    expect(
      buildGraphqlEntitiesSoupInput([
        { entityType: 'INITIATIVE', entityId: 'initiative' },
        { entityType: 'TASK', entityId: 'task' },
      ])
    ).toMatchObject({
      initial: {
        limit: 2,
        filters: {
          initiativeFilter: { literal: { id: 'initiative' } },
          documentFilter: { literal: { id: 'task' } },
        },
      },
    });
  });

  it('does not issue empty or unsupported lookups', () => {
    expect(buildGraphqlEntitiesSoupInput([])).toBeUndefined();
    expect(
      buildGraphqlEntitiesSoupInput([{ entityType: 'USER', entityId: 'user' }])
    ).toBeUndefined();
  });

  it('skips an entity type from a newer server', () => {
    const fromNewerServer = JSON.parse('"NEW_KIND"');
    expect(buildGraphqlEntitySoupInput(fromNewerServer, 'id')).toBeUndefined();
  });
});

describe('non-email entity lookups', () => {
  it('select the same entity as the exact lookup, without a mail view', () => {
    const exact = buildGraphqlEntitySoupInput('FOREIGN_ENTITY', 'pr-1');
    const input = buildGraphqlNonEmailEntitySoupInput('FOREIGN_ENTITY', 'pr-1');
    expect(exact?.initial?.emailView).toBe('ALL');
    expect(input?.initial).not.toHaveProperty('emailView');
    const { emailView: _, ...rest } = exact!.initial!;
    expect(input).toEqual({ initial: rest });
    expect(input?.initial?.filters?.emailFilter).toEqual({
      tree: { literal: { threadId: nil } },
    });
  });

  it('skip entities that are not Soup items', () => {
    expect(
      buildGraphqlNonEmailEntitySoupInput('USER', 'user-1')
    ).toBeUndefined();
  });
});

describe('database rows', () => {
  it('join a batch by their own ids', () => {
    expect(
      buildGraphqlEntitiesSoupInput([
        { entityType: 'DATABASE_ROW', entityId: 'row-2' },
        { entityType: 'DATABASE_ROW', entityId: 'row-1' },
      ])?.initial?.filters?.databaseRowFilter
    ).toEqual({
      or: {
        left: { literal: { id: 'row-1' } },
        right: { literal: { id: 'row-2' } },
      },
    });
  });

  it('are looked up one at a time by id with every other kind excluded', () => {
    expect(
      buildGraphqlEntitySoupInput(
        'DATABASE_ROW',
        '70000000-0000-0000-0000-000000000001'
      )
    ).toEqual({
      initial: {
        limit: 1,
        expand: true,
        sortMethod: 'UPDATED_AT',
        emailView: 'ALL',
        filters: {
          databaseRowFilter: {
            literal: { id: '70000000-0000-0000-0000-000000000001' },
          },
          calendarEventFilter: { literal: { id: nil } },
          documentFilter: { literal: { id: nil } },
          projectFilter: { literal: { projectIdSelf: nil } },
          chatFilter: { literal: { chatId: nil } },
          emailFilter: { tree: { literal: { threadId: nil } } },
          channelFilter: { literal: { channelId: nil } },
          channelThreadFilter: { literal: { threadId: nil } },
          callFilter: { literal: { callId: nil } },
          crmCompanyFilter: { literal: { id: nil } },
          foreignEntityFilter: { literal: { id: nil } },
        },
      },
    });
  });
});

describe('CRM contacts', () => {
  it('are looked up one at a time through their opt-in filter, with every other kind excluded', () => {
    expect(buildGraphqlCrmContactSoupInput('maya')).toEqual({
      initial: {
        limit: 1,
        expand: true,
        sortMethod: 'UPDATED_AT',
        emailView: 'ALL',
        filters: {
          crmContactFilter: { literal: { id: 'maya' } },
          calendarEventFilter: { literal: { id: nil } },
          documentFilter: { literal: { id: nil } },
          projectFilter: { literal: { projectIdSelf: nil } },
          chatFilter: { literal: { chatId: nil } },
          emailFilter: { tree: { literal: { threadId: nil } } },
          channelFilter: { literal: { channelId: nil } },
          channelThreadFilter: { literal: { threadId: nil } },
          callFilter: { literal: { callId: nil } },
          crmCompanyFilter: { literal: { id: nil } },
          foreignEntityFilter: { literal: { id: nil } },
        },
      },
    });
  });

  it('stay out of the lookup by entity type, which other callers rely on', () => {
    expect(buildGraphqlEntitySoupInput('CONTACT', 'maya')).toBeUndefined();
  });
});

describe('agent sessions', () => {
  const session = (n: number) => `80000000-0000-0000-0000-00000000000${n}`;

  it('join a batch by their own ids, beside other kinds', () => {
    const initial = buildGraphqlEntitiesSoupInput([
      { entityType: 'AGENT_SESSION', entityId: session(2) },
      { entityType: 'AGENT_SESSION', entityId: session(1) },
      { entityType: 'AGENT_SESSION', entityId: session(1) },
      { entityType: 'DOCUMENT', entityId: 'doc-1' },
    ])?.initial;
    expect(initial?.limit).toBe(3);
    expect(initial?.filters?.agentSessionFilter).toEqual({
      or: {
        left: { literal: { id: session(1) } },
        right: { literal: { id: session(2) } },
      },
    });
    expect(initial?.filters?.documentFilter).toEqual({
      literal: { id: 'doc-1' },
    });
  });

  it('stay out of a batch that names none', () => {
    expect(
      buildGraphqlEntitiesSoupInput([
        { entityType: 'DOCUMENT', entityId: 'doc-1' },
      ])?.initial?.filters
    ).not.toHaveProperty('agentSessionFilter');
  });

  it('are looked up one at a time by id with every other kind excluded', () => {
    expect(
      buildGraphqlEntitySoupInput('AGENT_SESSION', session(1))?.initial?.filters
    ).toEqual({
      agentSessionFilter: { literal: { id: session(1) } },
      calendarEventFilter: { literal: { id: nil } },
      documentFilter: { literal: { id: nil } },
      projectFilter: { literal: { projectIdSelf: nil } },
      chatFilter: { literal: { chatId: nil } },
      emailFilter: { tree: { literal: { threadId: nil } } },
      channelFilter: { literal: { channelId: nil } },
      channelThreadFilter: { literal: { threadId: nil } },
      callFilter: { literal: { callId: nil } },
      crmCompanyFilter: { literal: { id: nil } },
      foreignEntityFilter: { literal: { id: nil } },
    });
  });

  it('share the normalized identity of their Soup records', () => {
    expect(
      soupEntityRefKey({ entityType: 'AGENT_SESSION', entityId: session(1) })
    ).toBe(`GraphqlSoupAgentSession:${session(1)}`);
  });
});

describe('foreign entities', () => {
  const id = '90000000-0000-0000-0000-000000000001';

  it('uses the internal record id without enabling optimistic feed insertion', () => {
    expect(soupTagEntityType('foreignEntity')).toBeUndefined();
    expect(
      soupEntityRefKey({ entityType: 'FOREIGN_ENTITY', entityId: id })
    ).toBe(`GraphqlSoupForeignEntity:${id}`);
    expect(soupEntityKey({ type: 'foreign', id })).toBe(
      `GraphqlSoupForeignEntity:${id}`
    );
  });

  it('selects one foreign record and excludes unrelated kinds', () => {
    const input = buildGraphqlEntitySoupInput('FOREIGN_ENTITY', id);
    expect(input?.initial?.limit).toBe(1);
    expect(input?.initial?.filters).toMatchObject({
      foreignEntityFilter: { literal: { id } },
      documentFilter: { literal: { id: nil } },
    });
  });

  it('selects distinct foreign record ids in a batch', () => {
    const input = buildGraphqlEntitiesSoupInput([
      { entityType: 'FOREIGN_ENTITY', entityId: id },
      { entityType: 'FOREIGN_ENTITY', entityId: 'foreign-2' },
      { entityType: 'FOREIGN_ENTITY', entityId: id },
      { entityType: 'DOCUMENT', entityId: 'document-1' },
    ]);
    expect(input?.initial?.limit).toBe(3);
    expect(input?.initial?.filters?.foreignEntityFilter).toEqual({
      or: {
        left: { literal: { id } },
        right: { literal: { id: 'foreign-2' } },
      },
    });
  });

  it('scopes foreign list membership to the foreign kind', () => {
    expect(
      soupFiltersForKind({}, 'GraphqlSoupForeignEntity')
    ).not.toHaveProperty('foreignEntityFilter');
    expect(
      soupFiltersForKind(
        { foreignEntityFilter: { literal: { id } } },
        'GraphqlSoupForeignEntity'
      )?.foreignEntityFilter
    ).toEqual({ literal: { id } });
  });
});

describe('filters for one kind', () => {
  const active = { literal: { notificationState: 'UNSEEN' as const } };
  const home: GraphqlEntityFilterAst = {
    calendarEventFilter: active,
    documentFilter: active,
    initiativeFilter: active,
    channelFilter: active,
    callFilter: { literal: { callId: nil } },
    favoritesOnly: false,
  };

  it('keeps the kind and the shared fields and excludes every other kind', () => {
    const filters = soupFiltersForKind(home, 'GraphqlSoupDocument');
    expect(filters).toMatchObject({
      documentFilter: active,
      favoritesOnly: false,
      calendarEventFilter: { literal: { id: nil } },
      emailFilter: { tree: { literal: { threadId: nil } } },
      channelFilter: { literal: { channelId: nil } },
    });
    expect(filters).not.toHaveProperty('initiativeFilter');
  });

  it('keeps every row of a default kind the list names no filter for', () => {
    const filters = soupFiltersForKind(home, 'GraphqlSoupChat');
    expect(filters).not.toHaveProperty('chatFilter');
    expect(filters?.documentFilter).toEqual({ literal: { id: nil } });
  });

  it('selects nothing for a kind the list excludes or does not opt into', () => {
    expect(soupFiltersForKind(home, 'GraphqlSoupCall')).toBeUndefined();
    expect(
      soupFiltersForKind(
        {
          documentFilter: {
            and: { left: active, right: { literal: { id: nil } } },
          },
        },
        'GraphqlSoupDocument'
      )
    ).toBeUndefined();
    expect(soupFiltersForKind({}, 'GraphqlSoupDatabaseRow')).toBeUndefined();
    expect(soupFiltersForKind(home, 'GraphqlSoupUnknown')).toBeUndefined();
  });

  it('keeps an opt-in kind the list names', () => {
    expect(
      soupFiltersForKind(home, 'GraphqlSoupInitiative')?.initiativeFilter
    ).toEqual(active);
  });
  it('retains explicit database-row filters when scoping by kind', () => {
    const databaseRowFilter = { literal: { id: 'row-1' } };
    expect(
      soupFiltersForKind({ databaseRowFilter }, 'GraphqlSoupDatabaseRow')
        ?.databaseRowFilter
    ).toEqual(databaseRowFilter);
  });
});

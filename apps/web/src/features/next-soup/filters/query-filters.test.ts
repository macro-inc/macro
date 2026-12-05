import type { EntityData } from '@entity';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import { createMemo, createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { TASK_STATUS_FILTERS } from './configs/task';
import { queryStateFrom } from './filter-store';
import { createQueryStore } from './filter-store/query-store';
import type { Query } from './filter-store/types';
import {
  entityMatchesProjectMembership,
  entityMatchesQuery,
  filterEntityByRequestBody,
  QUERY_FILTERS_BASE,
} from './query-filters';

const entity = (type: string, id: string, overrides: object = {}) =>
  ({ type, id, name: id, ownerId: 'owner', ...overrides }) as EntityData;

const documentItem = (id: string, overrides: object = {}): EntityData =>
  entity('document', id, overrides);

const taggedTaskItem = (id: string, optionIds: string[]): EntityData =>
  documentItem(id, {
    subType: { type: 'task' },
    properties: optionIds.map((optionId) => ({
      value: { type: 'SelectOption', value: [optionId] },
    })),
  });

const taskItem = (id: string): EntityData =>
  documentItem(id, { subType: { type: 'task' } });

const emailItem = (id: string): EntityData => entity('email', id);

const calendarEventItem = (id: string): EntityData =>
  entity('calendar_event', id);

const chatItem = (id: string, overrides: object = {}): EntityData =>
  entity('chat', id, overrides);

// A folder entity names its parent folder `projectId`.
const projectItem = (id: string, overrides: object = {}): EntityData =>
  entity('project', id, overrides);

describe('entityMatchesQuery', () => {
  it('rejects entity types the query never references (nil-fill gating)', () => {
    // An email-scoped list: only threadId is referenced, everything else is
    // nil-filled by defineQueryFilters.
    const query: Query = { include: { threadId: ['thread-1'] } };

    expect(entityMatchesQuery(emailItem('thread-1'), query)).toBe(true);
    // A freshly created task/doc must NOT leak into an email-scoped list.
    expect(entityMatchesQuery(documentItem('doc-1'), query)).toBe(false);
    expect(entityMatchesQuery(calendarEventItem('event-1'), query)).toBe(false);
    expect(entityMatchesQuery(chatItem('chat-1'), query)).toBe(false);
  });

  it('honors explicit id lists (items-mode refs)', () => {
    const query: Query = { include: { documentId: ['doc-1', 'doc-2'] } };

    expect(entityMatchesQuery(documentItem('doc-1'), query)).toBe(true);
    expect(entityMatchesQuery(documentItem('doc-2'), query)).toBe(true);
    expect(entityMatchesQuery(documentItem('doc-3'), query)).toBe(false);
    expect(entityMatchesQuery(emailItem('thread-1'), query)).toBe(false);
  });

  it('accepts any in-type item when the type is scoped by a non-id field', () => {
    // Referencing the document target via owner keeps documentId un-nil-filled,
    // so a new document owned by that user still matches optimistically.
    const query: Query = { include: { documentOwnerId: ['macro|me@x.com'] } };

    expect(
      entityMatchesQuery(
        documentItem('doc-new', { ownerId: 'macro|me@x.com' }),
        query
      )
    ).toBe(true);
    expect(
      entityMatchesQuery(
        documentItem('doc-other', { ownerId: 'macro|other@x.com' }),
        query
      )
    ).toBe(false);
    expect(entityMatchesQuery(emailItem('thread-1'), query)).toBe(false);
  });

  it('filters documents by sub type', () => {
    const query: Query = { include: { subType: ['task'] } };

    expect(
      entityMatchesQuery(
        documentItem('doc-task', { subType: { type: 'task' } }),
        query
      )
    ).toBe(true);
    expect(
      entityMatchesQuery(
        documentItem('doc-note', { subType: { type: 'note' } }),
        query
      )
    ).toBe(false);
  });

  it('rejects everything for an empty items-mode query', () => {
    const query: Query = { include: {} };

    expect(entityMatchesQuery(documentItem('doc-1'), query)).toBe(false);
    expect(entityMatchesQuery(emailItem('thread-1'), query)).toBe(false);
  });

  it('enforces an active tag filter within the scoped type', () => {
    // A task list scoped to a single tag option: a freshly created untagged
    // task is in-type but must not leak into a tag-scoped list.
    const query: Query = {
      include: {
        subType: ['task'],
        tagFilters: [{ propertyId: 'def-1', type: 'select', value: 'opt-1' }],
      },
    };

    expect(
      entityMatchesQuery(taggedTaskItem('doc-tagged', ['opt-1']), query)
    ).toBe(true);
    expect(entityMatchesQuery(taskItem('doc-untagged'), query)).toBe(false);
    expect(
      entityMatchesQuery(taggedTaskItem('doc-other-tag', ['opt-2']), query)
    ).toBe(false);
  });

  it('requires every option under tagFilterMode "all"', () => {
    const query: Query = {
      include: {
        subType: ['task'],
        tagFilterMode: 'all',
        tagFilters: [
          { propertyId: 'def-1', type: 'select', value: 'opt-1' },
          { propertyId: 'def-2', type: 'select', value: 'opt-2' },
        ],
      },
    };

    expect(
      entityMatchesQuery(taggedTaskItem('doc-both', ['opt-1', 'opt-2']), query)
    ).toBe(true);
    expect(
      entityMatchesQuery(taggedTaskItem('doc-one', ['opt-1']), query)
    ).toBe(false);
  });
  it('enforces category intent and exact retained statuses for optimistic inserts', () => {
    const task = documentItem('custom-task', {
      fileType: 'md',
      subType: { type: 'task', is_completed: true },
      properties: [
        {
          definition: { id: SYSTEM_PROPERTY_IDS.STATUS },
          value: { type: 'SelectOption', value: ['custom-status'] },
        },
      ],
    });
    const completed: Query = {
      include: { subType: ['task'] },
      taskStatusCategories: { include: ['completed'] },
    };
    expect(
      entityMatchesQuery(
        task,
        completed,
        new Map([['custom-status', 'started']])
      )
    ).toBe(false);
    expect(
      entityMatchesQuery(
        task,
        completed,
        new Map([['custom-status', 'completed']])
      )
    ).toBe(true);
    expect(entityMatchesQuery(task, completed, new Map())).toBe(false);
    expect(
      entityMatchesQuery(
        task,
        {
          include: { subType: ['task'] },
          taskStatusCategories: { exclude: ['completed', 'canceled'] },
        },
        new Map()
      )
    ).toBe(true);
    expect(
      entityMatchesQuery(
        task,
        {
          include: {
            subType: ['task'],
            properties: [
              {
                propertyId: SYSTEM_PROPERTY_IDS.STATUS,
                type: 'select',
                value: 'another-status',
              },
            ],
          },
        },
        new Map()
      )
    ).toBe(false);
  });
  it('filters custom backlog statuses by category and Duplicate by exact status', () => {
    const backlog = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-backlog'
    );
    const duplicate = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-duplicate'
    );
    const canceled = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-canceled'
    );
    const completed = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-completed'
    );
    if (!backlog || !duplicate || !canceled || !completed)
      throw new Error('Missing task status filter');

    const backlogTask = documentItem('backlog-task', {
      fileType: 'md',
      subType: { type: 'task' },
      properties: [
        {
          definition: { id: SYSTEM_PROPERTY_IDS.STATUS },
          value: { type: 'SelectOption', value: ['custom-backlog'] },
        },
      ],
    });
    const duplicateTask = documentItem('duplicate-task', {
      fileType: 'md',
      subType: { type: 'task' },
      properties: [
        {
          definition: { id: SYSTEM_PROPERTY_IDS.STATUS },
          value: {
            type: 'SelectOption',
            value: [PROPERTY_OPTION_IDS.STATUS.DUPLICATE],
          },
        },
      ],
    });
    const canceledTask = documentItem('canceled-task', {
      fileType: 'md',
      subType: { type: 'task' },
      properties: [
        {
          definition: { id: SYSTEM_PROPERTY_IDS.STATUS },
          value: { type: 'SelectOption', value: ['custom-canceled'] },
        },
      ],
    });
    const categories = new Map([
      ['custom-backlog', 'backlog' as const],
      ['custom-canceled', 'canceled' as const],
    ]);
    const backlogQuery = {
      include: { subType: ['task'] },
      ...(typeof backlog.query === 'function'
        ? backlog.query({})
        : backlog.query),
    };
    const duplicateFilterQuery =
      typeof duplicate.query === 'function'
        ? duplicate.query({})
        : duplicate.query;
    const duplicateQuery: Query = {
      ...duplicateFilterQuery,
      include: {
        ...duplicateFilterQuery.include,
        subType: ['task'],
      },
    };
    const canceledQuery = {
      include: { subType: ['task'] },
      ...(typeof canceled.query === 'function'
        ? canceled.query({})
        : canceled.query),
    };

    expect(entityMatchesQuery(backlogTask, backlogQuery, categories)).toBe(
      true
    );
    expect(entityMatchesQuery(duplicateTask, backlogQuery, categories)).toBe(
      false
    );
    expect(entityMatchesQuery(duplicateTask, duplicateQuery, categories)).toBe(
      true
    );
    expect(entityMatchesQuery(canceledTask, duplicateQuery, categories)).toBe(
      false
    );
    expect(entityMatchesQuery(duplicateTask, canceledQuery, categories)).toBe(
      true
    );
    expect(entityMatchesQuery(canceledTask, canceledQuery, categories)).toBe(
      true
    );
    expect(
      backlog.predicate(backlogTask, { taskStatusCategories: categories })
    ).toBe(true);
    expect(
      duplicate.predicate(duplicateTask, { taskStatusCategories: categories })
    ).toBe(true);
    expect(
      duplicate.predicate(canceledTask, {
        taskStatusCategories: categories,
        taskStatusQuery: canceledQuery,
      })
    ).toBe(false);
    expect(
      canceled.predicate(duplicateTask, { taskStatusCategories: categories })
    ).toBe(true);
    expect(
      completed.predicate(duplicateTask, { taskStatusCategories: categories })
    ).toBe(false);
  });
  it('rechecks status admission when only category intent changes', () => {
    createRoot((dispose) => {
      const store = createQueryStore({
        initial: {
          include: { subType: ['task'] },
          taskStatusCategories: { include: ['completed'] },
        },
      });
      const task = documentItem('task', {
        fileType: 'md',
        subType: { type: 'task' },
        properties: [
          {
            definition: { id: SYSTEM_PROPERTY_IDS.STATUS },
            value: { type: 'SelectOption', value: ['custom-status'] },
          },
        ],
      });
      const categories = new Map([['custom-status', 'started' as const]]);
      const admitted = createMemo(() =>
        entityMatchesQuery(task, queryStateFrom(store.state), categories)
      );

      expect(admitted()).toBe(false);
      store.set({ taskStatusCategories: { include: ['started'] } });
      expect(admitted()).toBe(true);
      dispose();
    });
  });
});

describe('filterEntityByRequestBody', () => {
  it('excludes calendar events from typed queries using the base filters', () => {
    expect(QUERY_FILTERS_BASE.calendar_event_filters).toEqual({
      calendar_event_ids: ['00000000-0000-0000-0000-000000000000'],
    });
    expect(
      filterEntityByRequestBody(calendarEventItem('event-1'), {
        ...QUERY_FILTERS_BASE,
      })
    ).toBe(false);
  });

  it('only accepts agent sessions when the body opts into them', () => {
    const session = entity('agent_session', 'session-1', {
      ownerId: 'macro|a@example.com',
    });

    expect(filterEntityByRequestBody(session, {})).toBe(false);
    expect(filterEntityByRequestBody(session, { ...QUERY_FILTERS_BASE })).toBe(
      false
    );
    expect(
      filterEntityByRequestBody(session, {
        agent_session_filters: { include: true },
      })
    ).toBe(true);
    expect(
      filterEntityByRequestBody(session, {
        agent_session_filters: { owners: ['macro|a@example.com'] },
      })
    ).toBe(true);
    expect(
      filterEntityByRequestBody(session, {
        agent_session_filters: {
          include: true,
          owners: ['macro|b@example.com'],
        },
      })
    ).toBe(false);
  });
});

describe('initiative cache membership', () => {
  const initiative = entity('initiative', 'initiative', {
    name: 'Launch',
    createdAt: '2026-09-01',
    updatedAt: '2026-09-26',
    properties: [],
  });
  it('requires explicit initiative inclusion and never confuses projects with folders', () => {
    expect(filterEntityByRequestBody(initiative, {})).toBe(false);
    expect(
      filterEntityByRequestBody(initiative, { ...QUERY_FILTERS_BASE })
    ).toBe(false);
    expect(
      filterEntityByRequestBody(initiative, {
        project_filters: { project_ids: ['initiative'] },
      })
    ).toBe(false);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { initiative_ids: ['initiative'] },
      })
    ).toBe(true);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { initiative_ids: ['another'] },
      })
    ).toBe(false);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { include: true, owners: ['owner'] },
      })
    ).toBe(true);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { include: true, owners: ['another'] },
      })
    ).toBe(false);
  });

  it.each([
    { name: 'launch' },
    { name: '' },
    { due_after: '2026-09-01T00:00:00Z' },
    { due_before: '2026-09-30T00:00:00Z' },
  ])('retains initiatives requested by %j', (filters) => {
    // Each present value expands to a positive server literal. An empty name
    // is still a literal, and include:false does not negate the other filters.
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: filters,
      })
    ).toBe(true);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { include: false, ...filters },
      })
    ).toBe(true);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { ...filters, initiative_ids: ['another'] },
      })
    ).toBe(false);
    expect(
      filterEntityByRequestBody(initiative, {
        initiative_filters: { ...filters, owners: ['another'] },
      })
    ).toBe(false);
  });

  it.each([
    {},
    { include: false },
    { initiative_ids: [], owners: [] },
    { name: null, due_after: null, due_before: null },
  ])(
    'keeps initiatives excluded when filters have no literals: %j',
    (filters) => {
      expect(
        filterEntityByRequestBody(initiative, {
          initiative_filters: filters,
        })
      ).toBe(false);
    }
  );
});

describe('entityMatchesProjectMembership', () => {
  const PROJECT = 'proj-1';

  it('gates documents by their projectId', () => {
    expect(
      entityMatchesProjectMembership(
        documentItem('doc-in', { projectId: PROJECT }),
        PROJECT
      )
    ).toBe(true);
    // A task created/opened outside the folder must not leak in.
    expect(
      entityMatchesProjectMembership(
        documentItem('doc-other', { projectId: 'proj-2' }),
        PROJECT
      )
    ).toBe(false);
    // Root-level documents carry no project.
    expect(
      entityMatchesProjectMembership(
        documentItem('doc-root', { projectId: null }),
        PROJECT
      )
    ).toBe(false);
    expect(
      entityMatchesProjectMembership(documentItem('doc-none'), PROJECT)
    ).toBe(false);
  });

  it('gates chats by their projectId', () => {
    expect(
      entityMatchesProjectMembership(
        chatItem('chat-in', { projectId: PROJECT }),
        PROJECT
      )
    ).toBe(true);
    expect(
      entityMatchesProjectMembership(
        chatItem('chat-other', { projectId: 'proj-2' }),
        PROJECT
      )
    ).toBe(false);
  });

  it('gates child folders by their parent folder', () => {
    expect(
      entityMatchesProjectMembership(
        projectItem('sub-in', { projectId: PROJECT }),
        PROJECT
      )
    ).toBe(true);
    expect(
      entityMatchesProjectMembership(
        projectItem('sub-other', { projectId: 'proj-2' }),
        PROJECT
      )
    ).toBe(false);
    // The folder itself is not one of its own children.
    expect(
      entityMatchesProjectMembership(
        projectItem(PROJECT, { projectId: null }),
        PROJECT
      )
    ).toBe(false);
  });

  it('stays permissive for types with no project on the item', () => {
    expect(entityMatchesProjectMembership(emailItem('thread-1'), PROJECT)).toBe(
      true
    );
  });
});

import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { describe, expect, it } from 'vitest';
import { sidebarTaskSearchRequest } from './sidebar-task-search';

describe('sidebarTaskSearchRequest', () => {
  const request = sidebarTaskSearchRequest({
    query: 'test',
    matchType: 'partial',
    userId: 'viewer',
  });
  const filters = request.body.filters?.property_filters ?? [];
  const filteredDefinitions = filters.map(
    (filter) => filter.property_definition_id
  );

  it('finds tasks assigned to anyone, with or without a due date', () => {
    expect(filteredDefinitions).not.toContain(SYSTEM_PROPERTY_IDS.ASSIGNEES);
    expect(filteredDefinitions).not.toContain(SYSTEM_PROPERTY_IDS.DUE_DATE);
    expect(request.body.filters?.document_filters?.owners).toBeUndefined();
  });

  it('keeps closed tasks out of the bounded name search', () => {
    const status = filters.find(
      (filter) => filter.property_definition_id === SYSTEM_PROPERTY_IDS.STATUS
    );
    expect(status?.option_ids?.toSorted()).toEqual(
      [
        PROPERTY_OPTION_IDS.STATUS.BACKLOG,
        PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
        PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
        PROPERTY_OPTION_IDS.STATUS.IN_REVIEW,
      ].toSorted()
    );
    expect(request.body.search_on).toBe('name');
    expect(request.body.match_type).toBe('partial');
    expect(request.params.page_size).toBe(20);
  });
});

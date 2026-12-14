import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { SoupProperty } from '@service-storage/generated/schemas';
import { describe, expect, it } from 'vitest';
import {
  type CalendarTaskItem,
  calendarTaskRemovable,
} from './calendar-task-entity';

const VIEWER = 'macro|viewer@example.com';
const TEAMMATE = 'macro|teammate@example.com';

const assignees = (ids: readonly string[]): SoupProperty => ({
  id: 'assignees',
  definition: {
    id: SYSTEM_PROPERTY_IDS.ASSIGNEES,
    created_at: new Date(0).toISOString(),
    updated_at: new Date(0).toISOString(),
    data_type: 'ENTITY',
    display_name: 'Assignees',
    is_metadata: false,
    is_multi_select: true,
    is_system: true,
    owner: { scope: 'system' },
    specific_entity_type: 'USER',
  },
  value: {
    type: 'EntityReference',
    value: ids.map((entity_id) => ({ entity_type: 'USER', entity_id })),
  },
});

const task = (options: {
  assignedTo: readonly string[];
  due?: Date;
}): CalendarTaskItem => ({
  id: 'task-1',
  title: 'Review launch checklist',
  due: options.due,
  timed: false,
  completed: false,
  canceled: false,
  entity: {
    id: 'task-1',
    name: 'Review launch checklist',
    ownerId: TEAMMATE,
    type: 'document',
    fileType: 'md',
    subType: { type: 'task' },
    properties: [assignees(options.assignedTo)],
  },
});

const DUE = new Date(2026, 11, 18);
const ADDED = { added: true, planned: false, viewerId: VIEWER };

describe('calendarTaskRemovable', () => {
  it('lets a dated task assigned only to others leave, since adding it is why it shows', () => {
    expect(
      calendarTaskRemovable(task({ assignedTo: [TEAMMATE], due: DUE }), ADDED)
    ).toBe(true);
    expect(
      calendarTaskRemovable(task({ assignedTo: [], due: DUE }), ADDED)
    ).toBe(true);
  });

  it('keeps my own dated task, which stays listed through its date anyway', () => {
    expect(
      calendarTaskRemovable(
        task({ assignedTo: [TEAMMATE, VIEWER], due: DUE }),
        ADDED
      )
    ).toBe(false);
  });

  it('lets an undated task leave whoever it is assigned to', () => {
    expect(calendarTaskRemovable(task({ assignedTo: [VIEWER] }), ADDED)).toBe(
      true
    );
    expect(calendarTaskRemovable(task({ assignedTo: [TEAMMATE] }), ADDED)).toBe(
      true
    );
  });

  it('keeps tasks that planned time or no hand-add put on the list', () => {
    const teammates = task({ assignedTo: [TEAMMATE], due: DUE });
    expect(calendarTaskRemovable(teammates, { ...ADDED, planned: true })).toBe(
      false
    );
    expect(calendarTaskRemovable(teammates, { ...ADDED, added: false })).toBe(
      false
    );
  });
});

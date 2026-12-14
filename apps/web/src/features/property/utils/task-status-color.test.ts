import { statusGroupHeaderTint } from '@app/features/tasks-view/components/task-list/TaskGroupHeader';
import { resolveTaskStatusColor } from '@core/component/TaskStatusIcon';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import { taskStatusOwnColor } from './task-status';

const STATUS = PROPERTY_OPTION_IDS.STATUS;

/** A catalog copy of In Progress, renamed and recolored in Settings. */
const recolored = {
  id: 'team-doing',
  group: 'started',
  source_option_id: STATUS.IN_PROGRESS,
  color: '#E5484D',
};

/** A custom status in the completed category, with its own color. */
const custom = { id: 'team-shipped', group: 'completed', color: '#12A594' };

/** A catalog copy with no color set, which keeps its category color. */
const uncolored = { ...recolored, id: 'team-plain', color: null };

describe('taskStatusOwnColor', () => {
  it("reads the option's own color", () => {
    expect(taskStatusOwnColor(recolored)).toBe('#E5484D');
    expect(taskStatusOwnColor(custom)).toBe('#12A594');
  });

  it('has none for a bare id or an uncolored option', () => {
    expect(taskStatusOwnColor(STATUS.IN_PROGRESS)).toBeUndefined();
    expect(taskStatusOwnColor(uncolored)).toBeUndefined();
    expect(taskStatusOwnColor(undefined)).toBeUndefined();
  });
});

describe('resolveTaskStatusColor', () => {
  it("uses a recolored or custom status's own color", () => {
    expect(resolveTaskStatusColor(recolored)).toEqual({
      style: { color: '#E5484D' },
    });
    expect(resolveTaskStatusColor(custom)).toEqual({
      style: { color: '#12A594' },
    });
  });

  it('falls back to the category color when none is set', () => {
    expect(resolveTaskStatusColor(uncolored)).toEqual(
      resolveTaskStatusColor(STATUS.IN_PROGRESS)
    );
    expect(resolveTaskStatusColor(STATUS.IN_PROGRESS).style).toBeUndefined();
  });
});

describe('statusGroupHeaderTint', () => {
  it("tints a recolored status's header with its own color", () => {
    expect(statusGroupHeaderTint(recolored).style).toEqual({
      '--status-tint': '#E5484D',
    });
  });

  it('keeps the category tint when no color is set', () => {
    expect(statusGroupHeaderTint(uncolored)).toEqual(
      statusGroupHeaderTint(STATUS.IN_PROGRESS)
    );
    expect(statusGroupHeaderTint(STATUS.IN_PROGRESS).style).toBeUndefined();
  });
});

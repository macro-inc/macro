import { RoutineKnobEntityType } from '@service-scheduled-action/generated/schemas/routineKnobEntityType';
import { describe, expect, it, vi } from 'vitest';

// The selector's helpers import Quick Access, whose module pulls in the
// editor; only its bucket table matters here.
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({}),
}));

import { PICKABLE_ENTITY_TYPES } from '@property/editors/selectors/entityUtils';
import { knobPickerType, knobTypeOfPicked } from './core/knobs';

describe('the kinds an entity knob can name', () => {
  it('are what the entity selector can pick (except database rows), plus a whole database', () => {
    const picked = Object.values(RoutineKnobEntityType)
      .filter((type) => type !== 'database')
      .map(knobPickerType);
    // Routine code steps have no handle for an individual database row.
    const knobPickable = PICKABLE_ENTITY_TYPES.filter(
      (type) => type !== 'DATABASE_ROW'
    );
    expect(picked.toSorted()).toEqual(knobPickable.toSorted());
    // The selector can't pick a whole database; the knob lists them itself.
    expect(knobPickerType('database')).toBeUndefined();
  });

  it('take back each kind the selector picks', () => {
    for (const type of PICKABLE_ENTITY_TYPES) {
      if (type === 'DATABASE_ROW') continue;
      const kind = knobTypeOfPicked(type);
      expect(kind && knobPickerType(kind)).toBe(type);
    }
    expect(knobTypeOfPicked('DATABASE_ROW')).toBeUndefined();
  });
});

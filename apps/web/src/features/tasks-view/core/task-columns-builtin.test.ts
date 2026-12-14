import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import {
  isBuiltInPropertyDefinition,
  isCustomTaskColumn,
} from './task-columns';

const definition = (id: string, isSystem: boolean) => ({ id, isSystem });

describe('isBuiltInPropertyDefinition', () => {
  it('trusts the definition when it says it is a system one', () => {
    expect(isBuiltInPropertyDefinition(definition('anything', true))).toBe(
      true
    );
  });

  it('falls back to the system property ids', () => {
    for (const id of Object.values(SYSTEM_PROPERTY_IDS)) {
      expect(isBuiltInPropertyDefinition(definition(id, false))).toBe(true);
    }
  });

  it('treats a definition a person made as custom', () => {
    expect(isBuiltInPropertyDefinition(definition('user-made', false))).toBe(
      false
    );
  });
});

describe('isCustomTaskColumn', () => {
  const property = (id: string, isSystem: boolean) => ({
    kind: 'property' as const,
    definition: definition(id, isSystem),
  });

  it('is only a property column of a user-made definition', () => {
    expect(isCustomTaskColumn(property('user-made', false))).toBe(true);
    expect(
      isCustomTaskColumn(property(SYSTEM_PROPERTY_IDS.BLOCKING, false))
    ).toBe(false);
    expect(isCustomTaskColumn(property('shipped', true))).toBe(false);
    expect(isCustomTaskColumn({ kind: 'builtin' })).toBe(false);
  });
});

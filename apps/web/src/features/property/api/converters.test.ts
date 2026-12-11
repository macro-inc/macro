import type * as FeatureFlags from '@core/constant/featureFlags';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { entityPropertyFromApi, propertyValueToApi } from './converters';

// `enable-whole-day-dates` as each test sets it; every other flag as usual.
const flags = vi.hoisted(() => ({ wholeDays: false }));
vi.mock('@core/constant/featureFlags', async (importOriginal) => {
  const actual = await importOriginal<typeof FeatureFlags>();
  return {
    ...actual,
    isFeatureEnabled: (flag: FeatureFlags.Flag) =>
      'key' in flag && flag.key === actual.enableWholeDayDates.key
        ? flags.wholeDays
        : actual.isFeatureEnabled(flag),
  };
});

const definition = {
  id: 'trip',
  display_name: 'Trip',
  data_type: 'DATE_RANGE',
  is_multi_select: false,
  is_metadata: false,
  is_system: false,
  owner: { scope: 'user', user_id: 'macro|ada@example.com' },
  specific_entity_type: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
} as const;

const assignment = {
  id: 'assignment',
  entity_id: 'document-1',
  entity_type: 'DOCUMENT',
  property_definition_id: 'trip',
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
} as const;

describe('time-range property values', () => {
  it('reads two stored UTC midnights as an all-day range of local days', () => {
    const property = entityPropertyFromApi({
      definition,
      property: assignment,
      value: {
        type: 'DateRange',
        value: { start: '2026-03-01T00:00:00Z', end: '2026-03-05T00:00:00Z' },
      },
    });

    expect(property.valueType).toBe('DATE_RANGE');
    expect(property.value).toEqual({
      allDay: true,
      start: new Date(2026, 2, 1),
      end: new Date(2026, 2, 5),
    });
  });

  it('reads other stored instants as a timed range', () => {
    const property = entityPropertyFromApi({
      definition,
      property: assignment,
      value: {
        type: 'DateRange',
        value: { start: '2026-03-01T14:00:00Z', end: '2026-03-01T22:00:00Z' },
      },
    });

    expect(property.value).toEqual({
      allDay: false,
      start: new Date('2026-03-01T14:00:00Z'),
      end: new Date('2026-03-01T22:00:00Z'),
    });
  });

  it('stores all-day ranges as UTC midnights, timed ranges as instants, and clears an empty one', () => {
    expect(
      propertyValueToApi(
        {
          valueType: 'DATE_RANGE',
          value: {
            allDay: true,
            start: new Date(2026, 2, 1),
            end: new Date(2026, 2, 5),
          },
        },
        false
      )
    ).toEqual({
      type: 'date_range',
      value: {
        start: '2026-03-01T00:00:00.000Z',
        end: '2026-03-05T00:00:00.000Z',
      },
    });
    expect(
      propertyValueToApi(
        {
          valueType: 'DATE_RANGE',
          value: {
            allDay: false,
            start: new Date('2026-03-01T14:00:00Z'),
            end: new Date('2026-03-01T22:00:00Z'),
          },
        },
        false
      )
    ).toEqual({
      type: 'date_range',
      value: {
        start: '2026-03-01T14:00:00.000Z',
        end: '2026-03-01T22:00:00.000Z',
      },
    });
    expect(
      propertyValueToApi({ valueType: 'DATE_RANGE', value: null }, false)
    ).toBeNull();
  });
});

describe('date property values', () => {
  const dateDefinition = {
    ...definition,
    id: 'review',
    data_type: 'DATE',
  } as const;
  const dateAssignment = {
    ...assignment,
    property_definition_id: 'review',
  } as const;

  it('reads a date with its time of day set as timed, and one without as a whole day', () => {
    const timed = entityPropertyFromApi({
      definition: dateDefinition,
      property: dateAssignment,
      value: { type: 'Date', value: '2026-03-01T14:30:00Z', has_time: true },
    });
    const day = entityPropertyFromApi({
      definition: dateDefinition,
      property: dateAssignment,
      value: { type: 'Date', value: '2026-03-01T00:00:00Z' },
    });

    expect(timed).toMatchObject({
      valueType: 'DATE',
      value: new Date('2026-03-01T14:30:00Z'),
      hasTime: true,
    });
    expect(day.valueType).toBe('DATE');
    expect('hasTime' in day).toBe(false);
  });

  it('sends has_time only for a date with its time of day set', () => {
    const at = new Date('2026-03-01T14:30:00Z');

    expect(
      propertyValueToApi({ valueType: 'DATE', value: at, hasTime: true }, false)
    ).toEqual({
      type: 'date',
      value: '2026-03-01T14:30:00.000Z',
      has_time: true,
    });
    expect(propertyValueToApi({ valueType: 'DATE', value: at }, false)).toEqual(
      { type: 'date', value: '2026-03-01T14:30:00.000Z' }
    );
  });

  describe('whole days', () => {
    const systemTimeZone = process.env.TZ;
    afterEach(() => {
      process.env.TZ = systemTimeZone;
      flags.wholeDays = false;
    });
    const read = (value: string) =>
      entityPropertyFromApi({
        definition: dateDefinition,
        property: dateAssignment,
        value: { type: 'Date', value },
      }).value;

    it('keep the stored instant with the flag off', () => {
      process.env.TZ = 'America/Los_Angeles';
      flags.wholeDays = false;

      expect(read('2026-12-05T00:00:00Z')).toEqual(
        new Date('2026-12-05T00:00:00Z')
      );
      expect(
        propertyValueToApi(
          { valueType: 'DATE', value: new Date(2026, 11, 5, 23, 59, 59, 999) },
          false
        )
      ).toEqual({ type: 'date', value: '2026-12-06T07:59:59.999Z' });
    });

    it('read and write the same calendar day west of UTC with the flag on', () => {
      process.env.TZ = 'America/Los_Angeles';
      flags.wholeDays = true;

      expect(read('2026-12-05T00:00:00Z')).toEqual(new Date(2026, 11, 5));
      expect(read('2026-12-05T08:00:00Z')).toEqual(
        new Date('2026-12-05T08:00:00Z')
      );
      expect(
        propertyValueToApi(
          { valueType: 'DATE', value: new Date(2026, 11, 5, 23, 59, 59, 999) },
          false
        )
      ).toEqual({ type: 'date', value: '2026-12-05T00:00:00.000Z' });
      expect(
        propertyValueToApi(
          {
            valueType: 'DATE',
            value: new Date('2026-12-05T23:30:00Z'),
            hasTime: true,
          },
          false
        )
      ).toEqual({
        type: 'date',
        value: '2026-12-05T23:30:00.000Z',
        has_time: true,
      });
    });
  });
});

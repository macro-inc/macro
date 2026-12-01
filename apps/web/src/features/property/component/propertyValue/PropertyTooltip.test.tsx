import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import type { DateProperty } from '../../types';
import { PropertyTooltip } from './PropertyTooltip';

afterEach(cleanup);

const due = (value: Date | null): DateProperty => ({
  propertyId: 'due',
  propertyDefinitionId: '00000001-0000-0000-0000-000000000004',
  displayName: 'Due Date',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'DATE',
  value,
});

it('says no due date is set for an empty due date', () => {
  render(() => <PropertyTooltip property={due(null)} />);
  expect(screen.getByText('No Due Date set')).toBeTruthy();
});

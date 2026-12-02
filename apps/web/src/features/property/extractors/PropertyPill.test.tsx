/**
 * @vitest-environment jsdom
 */

import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  PropertyRootContext,
  type PropertyRootContextValue,
} from '../core/context';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';
import { PropertyIcon } from './PropertyIcon';
import { PropertyPill } from './PropertyPill';

vi.mock('@ui', async () => {
  const badge = await import('../../../components/ui/components/Badge');
  const { cn } = await import('../../../components/ui/utils/classname');
  return { ...badge, cn };
});

const property: Property = {
  propertyId: 'status-property',
  propertyDefinitionId: 'status-definition',
  displayName: 'Status',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'SELECT_STRING',
  value: ['in-progress'],
};

function context(
  canEdit: boolean,
  value: Property,
  onEdit = vi.fn()
): PropertyRootContextValue {
  return {
    property: () => value,
    pickedEntityName: () => undefined,
    canEdit: () => canEdit,
    onEdit,
    editorOpen: () => false,
    openEditor: vi.fn(),
    closeEditor: vi.fn(),
  };
}

afterEach(cleanup);

describe('PropertyPill', () => {
  it('remains passive when the property is read-only', () => {
    render(() => (
      <PropertyRootContext.Provider value={context(false, property)}>
        <PropertyPill>Status</PropertyPill>
      </PropertyRootContext.Provider>
    ));

    const pill = screen.getByRole('button', { name: 'Status' });
    expect(pill.classList).not.toContain(
      'not-touch:not-disabled:hover:overlay-hover'
    );
    expect(pill.getAttribute('aria-disabled')).toBe('true');
    expect(pill.dataset.readonly).toBe('');
  });

  it('preserves an unavailable status glyph in a property pill', () => {
    const selected: Property = {
      ...property,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
      value: ['unresolved-status'],
    };
    const result = render(() => (
      <PropertyRootContext.Provider value={context(false, selected)}>
        <PropertyPill>
          <PropertyIcon property={selected} />
          Unavailable status
        </PropertyPill>
      </PropertyRootContext.Provider>
    ));
    expect(
      result.container.querySelector('[aria-label="Task: Unavailable status"]')
    ).not.toBeNull();
  });

  it('mutes an empty property', () => {
    render(() => (
      <PropertyRootContext.Provider
        value={context(true, { ...property, value: null })}
      >
        <PropertyPill>Set status</PropertyPill>
      </PropertyRootContext.Provider>
    ));

    expect(screen.getByRole('button').classList).toContain(
      'text-ink-extra-muted'
    );
  });
});

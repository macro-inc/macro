import { shareItemTypeToAccessInheritanceRef } from '@queries/share/access-inheritance';
import { fireEvent, render } from '@solidjs/testing-library';
import { describe, expect, it, vi } from 'vitest';
import {
  AccessInheritanceBannerView,
  showsAccessInheritanceCard,
} from './AccessInheritanceBanner';

describe('shareItemTypeToAccessInheritanceRef', () => {
  it('maps supported container-filed item types to GraphQL entity refs', () => {
    expect(shareItemTypeToAccessInheritanceRef('document', 'doc-1')).toEqual({
      type: 'DOCUMENT',
      id: 'doc-1',
    });
    expect(shareItemTypeToAccessInheritanceRef('project', 'fld-1')).toEqual({
      type: 'PROJECT',
      id: 'fld-1',
    });
    expect(shareItemTypeToAccessInheritanceRef('initiative', 'init-1')).toEqual(
      {
        type: 'INITIATIVE',
        id: 'init-1',
      }
    );
    expect(shareItemTypeToAccessInheritanceRef('database', 'db-1')).toEqual({
      type: 'DATABASE',
      id: 'db-1',
    });
    expect(shareItemTypeToAccessInheritanceRef('form', 'form-1')).toEqual({
      type: 'FORM',
      id: 'form-1',
    });
    expect(shareItemTypeToAccessInheritanceRef('email', 'em-1')).toEqual({
      type: 'EMAIL_THREAD',
      id: 'em-1',
    });
  });

  it('returns undefined for unsupported item types or empty ids', () => {
    expect(
      shareItemTypeToAccessInheritanceRef('call', 'call-1')
    ).toBeUndefined();
    expect(
      shareItemTypeToAccessInheritanceRef('external_chat', 'chat-1')
    ).toBeUndefined();
    expect(shareItemTypeToAccessInheritanceRef('document', '')).toBeUndefined();
  });
});

const FILED_IN_PROJECT = {
  parentContainerId: 'folder-1',
  parentContainerName: 'Website Redesign',
  parentInitiativeId: 'init-1',
};

describe('AccessInheritanceBannerView', () => {
  it('lets the owner stop inheriting from the parent', () => {
    const onToggle = vi.fn();
    const { getByRole } = render(() => (
      <AccessInheritanceBannerView
        state={{ inheritsParentAccess: true, ...FILED_IN_PROJECT }}
        canChange
        pending={false}
        onToggle={onToggle}
      />
    ));

    expect(getByRole('group', { name: 'Parent access' }).textContent).toContain(
      FILED_IN_PROJECT.parentContainerName
    );
    fireEvent.click(getByRole('button', { name: 'Stop inheriting' }));
    expect(onToggle).toHaveBeenCalledWith(false);
  });

  it('lets the owner restore inheritance on custom access', () => {
    const onToggle = vi.fn();
    const { getByRole } = render(() => (
      <AccessInheritanceBannerView
        state={{ inheritsParentAccess: false, ...FILED_IN_PROJECT }}
        canChange
        pending={false}
        onToggle={onToggle}
      />
    ));

    fireEvent.click(getByRole('button', { name: 'Restore inheritance' }));
    expect(onToggle).toHaveBeenCalledWith(true);
  });

  it('shows the state without a toggle to people who cannot change it', () => {
    const { getByRole, queryByRole } = render(() => (
      <AccessInheritanceBannerView
        state={{
          inheritsParentAccess: false,
          parentContainerId: null,
          parentContainerName: null,
          parentInitiativeId: null,
        }}
        canChange={false}
        pending={false}
        onToggle={vi.fn()}
      />
    ));

    expect(getByRole('group', { name: 'Parent access' })).toBeTruthy();
    expect(queryByRole('button')).toBeNull();
  });
});

describe('showsAccessInheritanceCard', () => {
  const UNFILED = {
    parentContainerId: null,
    parentContainerName: null,
    parentInitiativeId: null,
  };

  it('shows the card for a filed item either way', () => {
    expect(
      showsAccessInheritanceCard({
        inheritsParentAccess: true,
        ...FILED_IN_PROJECT,
      })
    ).toBe(true);
    expect(
      showsAccessInheritanceCard({
        inheritsParentAccess: false,
        ...FILED_IN_PROJECT,
      })
    ).toBe(true);
  });

  it('hides it once an item with no visible parent inherits again', () => {
    expect(
      showsAccessInheritanceCard({ inheritsParentAccess: false, ...UNFILED })
    ).toBe(true);
    expect(
      showsAccessInheritanceCard({ inheritsParentAccess: true, ...UNFILED })
    ).toBe(false);
  });
});

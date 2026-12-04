import { shareItemTypeToAccessInheritanceRef } from '@queries/share/access-inheritance';
import { fireEvent, render } from '@solidjs/testing-library';
import { describe, expect, it, vi } from 'vitest';
import { AccessInheritanceBannerView } from './AccessInheritanceBanner';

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

describe('AccessInheritanceBannerView', () => {
  it('shows parent inheritance and lets owners restrict access', () => {
    const onToggle = vi.fn();
    const { getByText, getByRole } = render(() => (
      <AccessInheritanceBannerView
        state={{
          inheritsParentAccess: true,
          parentContainerId: 'folder-1',
          parentContainerName: 'Website Redesign',
          parentInitiativeId: 'init-1',
        }}
        isOwner
        pending={false}
        onToggle={onToggle}
      />
    ));

    expect(getByText('Inherits access from Website Redesign')).toBeTruthy();
    const button = getByRole('button', { name: 'Restrict access' });
    fireEvent.click(button);
    expect(onToggle).toHaveBeenCalledWith(false);
  });

  it('shows restricted state and lets owners restore inherited access', () => {
    const onToggle = vi.fn();
    const { getByText, getByRole } = render(() => (
      <AccessInheritanceBannerView
        state={{
          inheritsParentAccess: false,
          parentContainerId: 'folder-1',
          parentContainerName: 'Website Redesign',
          parentInitiativeId: 'init-1',
        }}
        isOwner
        pending={false}
        onToggle={onToggle}
      />
    ));

    expect(
      getByText('Restricted — does not inherit from Website Redesign')
    ).toBeTruthy();
    const button = getByRole('button', { name: 'Restore inherited access' });
    fireEvent.click(button);
    expect(onToggle).toHaveBeenCalledWith(true);
  });

  it('redacts unavailable parent names and hides the toggle for non-owners', () => {
    const onToggle = vi.fn();
    const { getByText, queryByRole } = render(() => (
      <AccessInheritanceBannerView
        state={{
          inheritsParentAccess: false,
          parentContainerId: null,
          parentContainerName: null,
          parentInitiativeId: null,
        }}
        isOwner={false}
        pending={false}
        onToggle={onToggle}
      />
    ));

    expect(getByText('Restricted — parent access disabled')).toBeTruthy();
    expect(queryByRole('button')).toBeNull();
  });
});

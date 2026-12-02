import { HoverCard } from '@core/component/HoverCard';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EntityData } from '../types/entity';
import {
  GlobalBulkEditEntityModal,
  openBulkEditModal,
} from './BulkEditEntityModal';

vi.mock('@core/util/createControlledOpenSignal', async () => {
  const { createSignal } = await import('solid-js');
  return { createControlledOpenSignal: (open: boolean) => createSignal(open) };
});
vi.mock('../queries/dss', () => ({
  createBulkDeleteDssItemsMutation: () => ({ mutateAsync: vi.fn() }),
}));
const rename = vi.hoisted(() => vi.fn());
vi.mock('../queries/rename', () => ({
  createBulkRenameDssEntityMutation: () => ({ mutateAsync: rename }),
}));
// The real selection renders item chips whose hover previews open on focus.
vi.mock('./components/EntityActionSelection', () => ({
  EntityActionSelection: () => (
    <HoverCard
      openDelay={0}
      trigger={<button type="button">Quarterly plan</button>}
      content={<div>File preview</div>}
    />
  ),
}));

afterEach(() => {
  // The modal's session outlives a render: close it so the next test starts
  // with no dialog open.
  const cancel = screen.queryByRole('button', { name: 'Cancel' });
  if (cancel) fireEvent.click(cancel);
  vi.useRealTimers();
});

describe('bulk-delete dialog focus', () => {
  it('opens without focusing an item chip or its preview', async () => {
    vi.useFakeTimers();
    const entity = { id: 'doc', type: 'document' } as EntityData;
    openBulkEditModal({ view: 'delete', entities: [entity] });
    render(() => <GlobalBulkEditEntityModal />);

    await vi.runAllTimersAsync();

    const chip = screen.getByRole('button', { name: 'Quarterly plan' });
    expect(document.activeElement).not.toBe(chip);
    expect(screen.getByRole('dialog').contains(document.activeElement)).toBe(
      true
    );
    expect(screen.queryByText('File preview')).toBeNull();
  });
});

describe('rename dialog focus', () => {
  it('opens on the name field with nothing over it', async () => {
    vi.useFakeTimers();
    const entity = {
      id: 'doc',
      type: 'document',
      name: 'Quarterly plan',
    } as EntityData;
    openBulkEditModal({ view: 'rename', entities: [entity] });
    render(() => <GlobalBulkEditEntityModal />);

    await vi.runAllTimersAsync();

    const field = screen.getByRole('textbox', { name: 'Name' });
    expect(document.activeElement).toBe(field);
    expect(screen.queryByText('File preview')).toBeNull();
  });

  it('leaves the Enter that opened it out of the name field', async () => {
    vi.useFakeTimers();
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const entity = {
      id: 'doc',
      type: 'document',
      name: 'Quarterly plan',
    } as EntityData;
    render(() => (
      <>
        <button
          type="button"
          onKeyDown={(event) => {
            if (event.key === 'Enter')
              openBulkEditModal({ view: 'rename', entities: [entity] });
          }}
        >
          Rename
        </button>
        <GlobalBulkEditEntityModal />
      </>
    ));
    screen.getByRole('button', { name: 'Rename' }).focus();

    await user.keyboard('{Enter}');
    await vi.runAllTimersAsync();

    expect(document.activeElement).toBe(
      screen.getByRole('textbox', { name: 'Name' })
    );
    expect(rename).not.toHaveBeenCalled();
  });
});

import type { EntityData } from '@entity';
import { beforeEach, expect, it, vi } from 'vitest';
import type { EntityActionListState } from './entity-action-context';

const mocks = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@app/features/reminders/reminder-composer', () => ({
  openReminderComposer: mocks.open,
}));

import { makeCreateReminderAction } from './make-create-reminder-action';

const entity = (type: EntityData['type'], id = 'thread') =>
  ({ type, id, name: 'Subject' }) as EntityData;
beforeEach(() => {
  vi.clearAllMocks();
});

it.each([
  'document',
  'chat',
  'channel',
  'channel_thread',
  'crm_company',
  'crm_contact',
  'project',
  'call',
  'calendar_event',
  'routine',
] as const)('does not offer or open reminders for %s', (type) => {
  const action = makeCreateReminderAction();
  expect(action.canExecute(entity(type))).toBe(false);
  action.execute([entity(type)]);
  expect(mocks.open).not.toHaveBeenCalled();
});
it('opens an email and defers navigation until the save succeeds', async () => {
  const onSaved = vi.fn();
  const target = entity('email');
  const action = makeCreateReminderAction({ onEmailSaved: onSaved });
  expect(action.canExecute(target)).toBe(true);
  action.execute([target]);
  expect(onSaved).not.toHaveBeenCalled();
  await mocks.open.mock.calls[0][1].onCreated();
  expect(onSaved).toHaveBeenCalledOnce();
});
it('advances to the current next row only after the email snooze has been saved', async () => {
  const previousNext = entity('email', 'previous-next');
  const next = entity('email', 'next');
  const peekOffset = vi.fn(() => ({
    row: { id: previousNext.id, original: previousNext },
  }));
  const soup = {
    navigate: { peekOffset },
    selection: { clear: vi.fn() },
    focus: { set: vi.fn() },
  };
  const onNavigate = vi.fn();
  await makeCreateReminderAction().executeWithSoup(
    [entity('email')],
    soup as unknown as EntityActionListState,
    { advances: true, onNavigate }
  );
  expect(soup.selection.clear).not.toHaveBeenCalled();
  peekOffset.mockReturnValue({ row: { id: next.id, original: next } });
  await mocks.open.mock.calls[0][1].onCreated();
  expect(soup.focus.set).toHaveBeenCalledWith('next');
  expect(onNavigate).toHaveBeenCalledWith({
    actionId: 'create-reminder',
    entity: next,
  });
});
it('stays on the open row when the snoozed email is another row', async () => {
  const snoozed = entity('email', 'teak');
  const open = { type: 'email', id: 'yew' } as EntityData;
  const refocus = vi.fn();
  const rows: Record<string, { id: string; original: EntityData }> = {
    yew: { id: 'yew', original: open },
    teak: { id: 'teak', original: snoozed },
  };
  const soup = {
    navigate: { peekOffset: vi.fn() },
    selection: { clear: vi.fn() },
    focus: { id: () => 'teak', set: vi.fn() },
    items: {
      get: (id: string) => {
        const row = rows[id];
        return row && { ...row, isSelected: () => false };
      },
    },
    openEntity: () => ({ id: 'yew', refocus }),
  };
  const onNavigate = vi.fn();
  await makeCreateReminderAction().executeWithSoup(
    [snoozed],
    soup as unknown as EntityActionListState,
    { advances: true, onNavigate }
  );
  await mocks.open.mock.calls[0][1].onCreated();
  expect(refocus).toHaveBeenCalledOnce();
  expect(soup.focus.set).not.toHaveBeenCalled();
  expect(onNavigate).not.toHaveBeenCalled();
});

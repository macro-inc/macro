import { createRoot, createSignal } from 'solid-js';
import { expect, it } from 'vitest';
import { createArchivedChoice } from './archived-choice';

type Record = { id: string; teamId?: string; hidden?: boolean };

function choiceFor(record: Record) {
  const [userId, setUserId] = createSignal<string | undefined>('user-1');
  const [team, setTeam] = createSignal({ adminIds: ['user-1'] });
  const [current, setRecord] = createSignal<Record | undefined>(record);
  const { archived, setArchived, dispose } = createRoot((dispose) => {
    const [archived, setArchived] = createArchivedChoice({
      userId,
      // A fresh read of the team, like a team query's refetch.
      isAdmin: () => team().adminIds.includes(userId() ?? ''),
      record: current,
    });
    return { archived, setArchived, dispose };
  });
  return { archived, setArchived, dispose, setUserId, setTeam, setRecord };
}

it('keeps the Archived choice through edits to the record, archiving it included', () => {
  const choice = choiceFor({ id: 'company-1', teamId: 'team-1' });
  choice.setArchived(true);
  choice.setRecord({ id: 'company-1', teamId: 'team-1', hidden: true });
  choice.setTeam({ adminIds: ['user-1'] });
  choice.setUserId('user-1');
  expect(choice.archived()).toBe(true);
  choice.dispose();
});

it('goes back to Visible for another record, and stays there on the way back', () => {
  const choice = choiceFor({ id: 'company-1', teamId: 'team-1' });
  choice.setArchived(true);
  choice.setRecord({ id: 'company-2', teamId: 'team-1' });
  expect(choice.archived()).toBe(false);
  choice.setRecord({ id: 'company-1', teamId: 'team-1' });
  expect(choice.archived()).toBe(false);
  choice.dispose();
});

it('goes back to Visible when the user or their admin role changes', () => {
  const choice = choiceFor({ id: 'company-1', teamId: 'team-1' });
  choice.setArchived(true);
  choice.setUserId('user-2');
  choice.setUserId('user-1');
  expect(choice.archived()).toBe(false);

  choice.setArchived(true);
  choice.setTeam({ adminIds: [] });
  expect(choice.archived()).toBe(false);
  choice.setTeam({ adminIds: ['user-1'] });
  expect(choice.archived()).toBe(false);
  choice.dispose();
});

it('offers Archived only to an admin with a record open', () => {
  const choice = choiceFor({ id: 'company-1', teamId: 'team-1' });
  choice.setTeam({ adminIds: [] });
  choice.setArchived(true);
  expect(choice.archived()).toBe(false);
  choice.setRecord(undefined);
  choice.setArchived(true);
  expect(choice.archived()).toBe(false);
  choice.dispose();
});

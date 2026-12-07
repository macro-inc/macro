import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { TeammateIdentity } from './teammate-identity';

afterEach(cleanup);

it('shows the head read only without edits', () => {
  render(() => (
    <TeammateIdentity
      face={<span>face</span>}
      name="Atlas"
      role="Keeps the nightly exports running"
      status="Online"
      tone="live"
    />
  ));

  expect(screen.getByRole('heading', { name: 'Atlas' })).toBeTruthy();
  expect(screen.getByText('Keeps the nightly exports running')).toBeTruthy();
  expect(screen.queryByRole('button')).toBeNull();
  expect(screen.queryByRole('textbox')).toBeNull();
});

it('opens the portrait editor, renames and edits the role in place', async () => {
  const onEditFace = vi.fn();
  const onRename = vi.fn();
  const onRoleChange = vi.fn();
  render(() => (
    <TeammateIdentity
      face={<span>face</span>}
      name="Atlas"
      role="Keeps the nightly exports running"
      status="Online"
      tone="live"
      edits={{ onEditFace, onRename, onRoleChange }}
    />
  ));

  fireEvent.click(screen.getByRole('button', { name: /picture/ }));
  expect(onEditFace).toHaveBeenCalledOnce();

  const name = screen.getByRole('textbox', { name: 'Name' });
  fireEvent.input(name, { target: { value: 'Atlas Two' } });
  fireEvent.blur(name);
  expect(onRename).toHaveBeenCalledWith('Atlas Two');

  fireEvent.click(screen.getByRole('button', { name: 'Edit role' }));
  const role = await waitFor(() =>
    screen.getByRole('textbox', { name: 'Role' })
  );
  fireEvent.input(role, { target: { value: 'Owns releases' } });
  fireEvent.keyDown(role, { key: 'Enter' });
  await waitFor(() =>
    expect(onRoleChange).toHaveBeenCalledWith('Owns releases')
  );
  expect(screen.getByRole('button', { name: 'Edit role' })).toBeTruthy();
});

it('puts the role back on Escape', async () => {
  const onRoleChange = vi.fn();
  render(() => (
    <TeammateIdentity
      face={<span>face</span>}
      name="Atlas"
      role="Keeps the nightly exports running"
      status="Online"
      tone="live"
      edits={{ onEditFace: vi.fn(), onRename: vi.fn(), onRoleChange }}
    />
  ));

  fireEvent.click(screen.getByRole('button', { name: 'Edit role' }));
  const role = await waitFor(() =>
    screen.getByRole('textbox', { name: 'Role' })
  );
  fireEvent.input(role, { target: { value: 'Something else' } });
  fireEvent.keyDown(role, { key: 'Escape' });
  await waitFor(() =>
    expect(screen.getByText('Keeps the nightly exports running')).toBeTruthy()
  );
  expect(onRoleChange).not.toHaveBeenCalled();
});

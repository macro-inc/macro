import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { ContactRoleList } from './contact-role-property';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderRoleList(role: string | null = null) {
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(
        private callback: (entries: { isIntersecting: boolean }[]) => void
      ) {}
      observe() {
        this.callback([{ isIntersecting: true }]);
      }
      disconnect() {}
    }
  );
  const save = vi.fn(async (_role: string | null) => {});
  render(() => (
    <ContactRoleList
      role={role}
      save={save}
      errorMessage={() => 'Could not save'}
      invalidValue={() => false}
    />
  ));
  return { save };
}

async function openAddRole() {
  await userEvent.click(screen.getByRole('button', { name: 'Add role' }));
  return screen.findByRole('textbox', { name: 'Role' });
}

it('keeps the spaces typed between words of a role', async () => {
  const { save } = renderRoleList();
  const field = await openAddRole();

  await userEvent.type(field, 'Head of Sales{Enter}');

  expect(save).toHaveBeenCalledWith('Head of Sales');
});

it('marks a blank role under the field and never saves it', async () => {
  const { save } = renderRoleList();
  const field = await openAddRole();

  await userEvent.type(field, '   {Enter}');

  expect(field.getAttribute('aria-invalid')).toBe('true');
  expect(screen.getByRole('alert')).toBeTruthy();
  expect(save).not.toHaveBeenCalled();

  await userEvent.type(field, 'Owner');

  expect(field.getAttribute('aria-invalid')).toBe('false');
  expect(screen.queryByRole('alert')).toBeNull();
});

it('stops typing at the role limit and says so', async () => {
  renderRoleList();
  const field = (await openAddRole()) as HTMLInputElement;

  await userEvent.type(field, 'x'.repeat(120));

  expect(field.value).toHaveLength(100);
  const message = field.getAttribute('aria-describedby');
  expect(message && document.getElementById(message)).toBeTruthy();
});

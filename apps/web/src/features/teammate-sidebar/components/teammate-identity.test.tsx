import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ChangeTeammateRoleDialog,
  RenameTeammateDialog,
  TeammateActionsMenu,
} from '../views/shared/teammate-edit-dialogs';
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

describe('TeammateActionsMenu', () => {
  it('offers Rename, Change role, Change voice, Clone brain, and Remove agent actions', async () => {
    const onRename = vi.fn();
    const onChangeRole = vi.fn();
    const onChangeVoice = vi.fn();
    const onRemove = vi.fn();

    render(() => (
      <TeammateIdentity
        face={<span>face</span>}
        name="Atlas"
        role="Keeps the nightly exports running"
        status="Online"
        tone="live"
        menu={
          <TeammateActionsMenu
            name="Atlas"
            cloneBrain={{
              userId: 'macro|atlas@agents.macro.invalid',
              name: 'Atlas',
            }}
            onRename={onRename}
            onChangeRole={onChangeRole}
            onChangeVoice={onChangeVoice}
            onRemove={onRemove}
          />
        }
      />
    ));

    const trigger = screen.getByRole('button', { name: 'Actions for Atlas' });

    const choose = async (label: string) => {
      fireEvent.keyDown(trigger, { key: 'Enter' });
      const item = await waitFor(() =>
        screen.getByRole('menuitem', { name: label })
      );
      item.focus();
      fireEvent.keyDown(item, { key: 'Enter' });
      await waitFor(() =>
        expect(trigger.getAttribute('aria-expanded')).toBe('false')
      );
    };

    await choose('Rename');
    expect(onRename).toHaveBeenCalledOnce();

    await choose('Change role');
    expect(onChangeRole).toHaveBeenCalledOnce();

    await choose('Change voice');
    expect(onChangeVoice).toHaveBeenCalledOnce();

    await choose('Remove agent');
    expect(onRemove).toHaveBeenCalledOnce();

    fireEvent.keyDown(trigger, { key: 'Enter' });
    expect(
      await waitFor(() => screen.getByRole('menuitem', { name: 'Clone brain' }))
    ).toBeTruthy();
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getAllByRole('group')).toHaveLength(2);
  });

  it('hands focus to a dialog on open and restores it to the menu trigger on close', async () => {
    const [open, setOpen] = createSignal(false);
    let triggerElement: HTMLButtonElement | undefined;
    const restoreFocus = () => {
      if (triggerElement?.isConnected) triggerElement.focus();
    };

    render(() => (
      <>
        <TeammateActionsMenu
          name="Atlas"
          cloneBrain={{
            userId: 'macro|atlas@agents.macro.invalid',
            name: 'Atlas',
          }}
          triggerRef={(element) => {
            triggerElement = element;
          }}
          onRename={() => setOpen(true)}
          onChangeRole={vi.fn()}
          onChangeVoice={vi.fn()}
          onRemove={vi.fn()}
          onCloseAutoFocus={(event) => {
            if (open()) event.preventDefault();
          }}
        />
        <RenameTeammateDialog
          open={open()}
          name="Atlas"
          onClose={() => {
            setOpen(false);
            queueMicrotask(restoreFocus);
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            restoreFocus();
          }}
          onSave={vi.fn(() => Promise.resolve())}
        />
      </>
    ));

    const trigger = screen.getByRole('button', { name: 'Actions for Atlas' });
    trigger.focus();
    fireEvent.keyDown(trigger, { key: 'Enter' });
    const renameItem = await waitFor(() =>
      screen.getByRole('menuitem', { name: 'Rename' })
    );
    renameItem.focus();
    fireEvent.keyDown(renameItem, { key: 'Enter' });

    const input = await waitFor(() =>
      screen.getByRole<HTMLInputElement>('textbox', { name: 'Name' })
    );
    await waitFor(() => expect(document.activeElement).toBe(input));

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(open()).toBe(false));
    await waitFor(() => expect(document.activeElement).toBe(trigger));
  });
});

describe('RenameTeammateDialog', () => {
  it('validates, disables while saving, and submits the trimmed name', async () => {
    let finishSave!: () => void;
    const onSave = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          finishSave = resolve;
        })
    );
    const [open, setOpen] = createSignal(true);

    render(() => (
      <RenameTeammateDialog
        open={open()}
        name="Atlas"
        onClose={() => setOpen(false)}
        onSave={onSave}
      />
    ));

    const input = await waitFor(() =>
      screen.getByRole<HTMLInputElement>('textbox', { name: 'Name' })
    );
    const saveButton = () =>
      screen.getByRole<HTMLButtonElement>('button', { name: /Save/ });

    // Unchanged or blank input cannot be submitted.
    expect(saveButton().disabled).toBe(true);
    fireEvent.input(input, { target: { value: '   ' } });
    expect(saveButton().disabled).toBe(true);

    fireEvent.input(input, { target: { value: '  Atlas Prime  ' } });
    expect(saveButton().disabled).toBe(false);

    fireEvent.click(saveButton());
    await waitFor(() => expect(onSave).toHaveBeenCalledWith('Atlas Prime'));
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: 'Saving…' })
        .disabled
    ).toBe(true);
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: 'Cancel' }).disabled
    ).toBe(true);

    finishSave();
    await waitFor(() => expect(open()).toBe(false));
  });

  it('keeps the dialog and draft open on failure so the admin can retry', async () => {
    const onSave = vi
      .fn<(name: string) => Promise<void>>()
      .mockRejectedValueOnce(new Error('network'))
      .mockResolvedValueOnce(undefined);
    const [open, setOpen] = createSignal(true);

    render(() => (
      <RenameTeammateDialog
        open={open()}
        name="Atlas"
        onClose={() => setOpen(false)}
        onSave={onSave}
      />
    ));

    const input = await waitFor(() =>
      screen.getByRole<HTMLInputElement>('textbox', { name: 'Name' })
    );
    fireEvent.input(input, { target: { value: 'Atlas Two' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() =>
      expect(screen.getByRole('alert').textContent).toContain('Atlas')
    );
    expect(open()).toBe(true);
    expect(input.value).toBe('Atlas Two');

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(open()).toBe(false));
    expect(onSave).toHaveBeenCalledTimes(2);
  });

  it('validates the name length by Unicode code points rather than UTF-16 units', async () => {
    const onSave = vi.fn(() => Promise.resolve());
    const [open, setOpen] = createSignal(true);

    render(() => (
      <RenameTeammateDialog
        open={open()}
        name="Atlas"
        onClose={() => setOpen(false)}
        onSave={onSave}
      />
    ));

    const input = await waitFor(() =>
      screen.getByRole<HTMLInputElement>('textbox', { name: 'Name' })
    );
    expect(input.hasAttribute('maxlength')).toBe(false);

    // 64 ASCII + 1 emoji = 65 code points: rejected with a validation message.
    const tooLongName = `${'a'.repeat(64)}😀`;
    fireEvent.input(input, { target: { value: tooLongName } });
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled
    ).toBe(true);
    expect(screen.getByText(/at most 64 characters/i)).toBeTruthy();

    // 63 ASCII + 1 emoji = 65 UTF-16 code units, 64 code points: allowed.
    const exactLimitName = `${'a'.repeat(63)}😀`;
    fireEvent.input(input, { target: { value: exactLimitName } });
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled
    ).toBe(false);
    expect(screen.queryByText(/at most 64 characters/i)).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(onSave).toHaveBeenCalledWith(exactLimitName));
    await waitFor(() => expect(open()).toBe(false));
  });
});

describe('ChangeTeammateRoleDialog', () => {
  it('saves an updated role, allows clearing it, and keeps the draft on error', async () => {
    const onSave = vi
      .fn<(role: string) => Promise<void>>()
      .mockRejectedValueOnce(new Error('failed'))
      .mockResolvedValueOnce(undefined);
    const [open, setOpen] = createSignal(true);

    render(() => (
      <ChangeTeammateRoleDialog
        open={open()}
        name="Atlas"
        role="Helper"
        onClose={() => setOpen(false)}
        onSave={onSave}
      />
    ));

    const input = await waitFor(() =>
      screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Role' })
    );
    const saveButton = () =>
      screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });

    expect(saveButton().disabled).toBe(true);

    // Clearing an existing role is allowed by the backend.
    fireEvent.input(input, { target: { value: '   ' } });
    expect(saveButton().disabled).toBe(false);

    fireEvent.click(saveButton());
    await waitFor(() => expect(onSave).toHaveBeenCalledWith(''));
    await waitFor(() => expect(screen.getByRole('alert')).toBeTruthy());
    expect(open()).toBe(true);

    fireEvent.input(input, { target: { value: '  Owns nightly releases  ' } });
    expect(screen.queryByRole('alert')).toBeNull();
    fireEvent.click(saveButton());

    await waitFor(() =>
      expect(onSave).toHaveBeenLastCalledWith('Owns nightly releases')
    );
    await waitFor(() => expect(open()).toBe(false));
  });
});

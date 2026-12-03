/** @vitest-environment jsdom */
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { Dropdown } from './Dropdown';

afterEach(cleanup);

it('keeps an item with a disabled reason reachable, described, and inert', () => {
  const select = vi.fn();
  render(() => (
    <Dropdown open>
      <Dropdown.Trigger>Add</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.Item
          disabledReason="GPT OSS 120B doesn't support images"
          onSelect={select}
        >
          Add photos
        </Dropdown.Item>
        <Dropdown.Item>Add files</Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  ));
  const item = screen.getByRole('menuitem', { name: /Add photos/ });
  expect(item.getAttribute('aria-disabled')).toBe('true');
  expect(item.hasAttribute('data-disabled')).toBe(true);
  const files = screen.getByRole('menuitem', { name: 'Add files' });
  files.focus();
  fireEvent.keyDown(files, { key: 'ArrowUp' });
  expect(document.activeElement).toBe(item);
  const reason = document.getElementById(
    item.getAttribute('aria-describedby') ?? ''
  );
  expect(reason?.textContent).toBe("GPT OSS 120B doesn't support images");
  fireEvent.keyDown(item, { key: 'Enter' });
  fireEvent.click(item);
  expect(select).not.toHaveBeenCalled();
  expect(screen.getByRole('menu')).toBeTruthy();
});

it('closes a copy item on select and says it copied', async () => {
  const copy = vi.fn(() => Promise.resolve(true));
  const onOpenChange = vi.fn();
  render(() => (
    <Dropdown open onOpenChange={onOpenChange}>
      <Dropdown.Trigger>Actions</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.CopyItem onCopy={copy}>Copy link</Dropdown.CopyItem>
      </Dropdown.Content>
    </Dropdown>
  ));
  const item = screen.getByRole('menuitem', { name: 'Copy link' });
  item.focus();
  fireEvent.keyDown(item, { key: 'Enter' });
  expect(copy).toHaveBeenCalledOnce();
  await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  await waitFor(() =>
    expect(document.querySelector('[data-copy-announcer]')?.textContent).toBe(
      'Copied'
    )
  );
});

it('does not call disabled copy items', () => {
  const copy = vi.fn();
  render(() => (
    <Dropdown open>
      <Dropdown.Trigger>Actions</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.CopyItem disabled onCopy={copy}>
          Copy link
        </Dropdown.CopyItem>
      </Dropdown.Content>
    </Dropdown>
  ));
  fireEvent.click(screen.getByRole('menuitem', { name: 'Copy link' }));
  expect(copy).not.toHaveBeenCalled();
});

it.each([
  ['Item', undefined],
  ['Item', 'unless-shift'],
  ['CheckboxItem', undefined],
  ['CheckboxItem', 'unless-shift'],
] as const)(
  'selects a %s (closeOnSelect %s) without creating unowned computations',
  (kind, closeOnSelect) => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const select = vi.fn();
    render(() => (
      <Dropdown open>
        <Dropdown.Trigger>New</Dropdown.Trigger>
        <Dropdown.Content>
          {kind === 'Item' ? (
            <Dropdown.Item closeOnSelect={closeOnSelect} onSelect={select}>
              Task
            </Dropdown.Item>
          ) : (
            <Dropdown.CheckboxItem
              closeOnSelect={closeOnSelect}
              onChange={select}
            >
              Task
            </Dropdown.CheckboxItem>
          )}
        </Dropdown.Content>
      </Dropdown>
    ));
    const item = screen.getByRole(
      kind === 'Item' ? 'menuitem' : 'menuitemcheckbox',
      { name: 'Task' }
    );
    item.focus();
    fireEvent.keyDown(item, { key: 'Enter' });
    expect(select).toHaveBeenCalledOnce();
    const unowned = warn.mock.calls.filter((args) =>
      String(args[0]).includes('computations created outside a `createRoot`')
    );
    warn.mockRestore();
    expect(unowned).toEqual([]);
  }
);

// Portal ancestry, unlike visual z-order, is observable without a layout engine.
it('keeps nested submenu portals in the root menu host', async () => {
  const [open, setOpen] = createSignal(true);
  const host = document.createElement('div');
  document.body.append(host);
  const nextHost = document.createElement('div');
  document.body.append(nextHost);
  const [mount, setMount] = createSignal(host);
  const detachedHost = document.createElement('div');
  try {
    render(() => (
      <Dropdown open={open()} modal={false}>
        <Dropdown.Trigger>Actions</Dropdown.Trigger>
        <Dropdown.Content mount={mount()} aria-label="Root actions">
          <Dropdown.Sub open={open()}>
            <Dropdown.SubTrigger>More actions</Dropdown.SubTrigger>
            <Dropdown.SubContent aria-label="More actions">
              <Dropdown.Sub open={open()}>
                <Dropdown.SubTrigger>Nested actions</Dropdown.SubTrigger>
                <Dropdown.SubContent aria-label="Nested actions">
                  <Dropdown.Item>Last action</Dropdown.Item>
                </Dropdown.SubContent>
              </Dropdown.Sub>
            </Dropdown.SubContent>
          </Dropdown.Sub>
        </Dropdown.Content>
      </Dropdown>
    ));
    await waitFor(() => {
      expect(
        host.contains(screen.getByRole('menu', { name: 'More actions' }))
      ).toBe(true);
      expect(
        host.contains(screen.getByRole('menu', { name: 'Nested actions' }))
      ).toBe(true);
    });
    setOpen(false);
    expect(
      screen
        .getByRole('button', { name: 'Actions', hidden: true })
        .getAttribute('aria-expanded')
    ).toBe('false');
    setOpen(true);
    await waitFor(() =>
      expect(
        host.contains(screen.getByRole('menu', { name: 'Nested actions' }))
      ).toBe(true)
    );
    setMount(nextHost);
    await waitFor(() => {
      expect(
        nextHost.contains(screen.getByRole('menu', { name: 'More actions' }))
      ).toBe(true);
      expect(
        nextHost.contains(screen.getByRole('menu', { name: 'Nested actions' }))
      ).toBe(true);
    });
    setMount(detachedHost);
    await Promise.resolve();
    document.body.append(detachedHost);
    await waitFor(() =>
      expect(
        detachedHost.contains(
          screen.getByRole('menu', { name: 'Nested actions' })
        )
      ).toBe(true)
    );
  } finally {
    cleanup();
    host.remove();
    nextHost.remove();
    detachedHost.remove();
  }
});

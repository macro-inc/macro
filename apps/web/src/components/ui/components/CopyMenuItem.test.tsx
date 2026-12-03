/** @vitest-environment jsdom */
import {
  ContextMenuContent,
  CopyMenuItem,
  MenuItem,
  SubTrigger,
} from '@core/component/ContextMenu';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('closes the context menu on copy', async () => {
  const copy = vi.fn(() => Promise.resolve(true));
  const onOpenChange = vi.fn();
  vi.stubGlobal(
    'MutationObserver',
    class {
      observe() {}
      disconnect() {}
    }
  );
  render(() => (
    <ContextMenu onOpenChange={onOpenChange}>
      <ContextMenu.Trigger as="button">Actions</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenuContent>
          <CopyMenuItem text="Copy link" onCopy={copy} />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  ));
  fireEvent.contextMenu(screen.getByRole('button', { name: 'Actions' }));
  const item = screen.getByRole('menuitem', { name: 'Copy link' });
  item.focus();
  fireEvent.keyDown(item, { key: 'Enter' });
  expect(copy).toHaveBeenCalledOnce();
  await waitFor(() => expect(onOpenChange).toHaveBeenLastCalledWith(false));
});

it('does not activate a disabled context-menu copy item', () => {
  const copy = vi.fn();
  render(() => (
    <ContextMenu>
      <ContextMenu.Trigger as="button">Actions</ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenuContent>
          <CopyMenuItem text="Copy link" disabled onCopy={copy} />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  ));
  fireEvent.contextMenu(screen.getByRole('button', { name: 'Actions' }));
  fireEvent.click(screen.getByRole('menuitem', { name: 'Copy link' }));
  expect(copy).not.toHaveBeenCalled();
});

it('keeps a context submenu in its parent portal host', async () => {
  const host = document.createElement('div');
  document.body.append(host);
  try {
    render(() => (
      <ContextMenu>
        <ContextMenu.Trigger as="button">Actions</ContextMenu.Trigger>
        <ContextMenu.Portal mount={host}>
          <ContextMenuContent>
            <ContextMenu.Sub defaultOpen>
              <SubTrigger text="More actions" />
              <ContextMenuContent submenu>
                <MenuItem text="Nested action" />
              </ContextMenuContent>
            </ContextMenu.Sub>
          </ContextMenuContent>
        </ContextMenu.Portal>
      </ContextMenu>
    ));
    fireEvent.contextMenu(screen.getByRole('button', { name: 'Actions' }));
    await waitFor(() =>
      expect(
        host.contains(screen.getByRole('menuitem', { name: 'Nested action' }))
      ).toBe(true)
    );
  } finally {
    cleanup();
    host.remove();
  }
});

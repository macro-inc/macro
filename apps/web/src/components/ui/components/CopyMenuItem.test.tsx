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
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { Layer } from './Layer';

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

it('keeps context menus above the opener across portals and depth changes', async () => {
  const [depth, setDepth] = createSignal<0 | 3>(3);
  const [override, setOverride] = createSignal<2>();
  render(() => (
    <Layer depth={depth()}>
      <ContextMenu>
        <ContextMenu.Trigger as="button">Layered actions</ContextMenu.Trigger>
        <ContextMenu.Portal>
          <ContextMenuContent depth={override()}>
            <ContextMenu.Sub defaultOpen>
              <SubTrigger text="More actions" />
              <ContextMenuContent submenu>
                <MenuItem text="Nested action" />
              </ContextMenuContent>
            </ContextMenu.Sub>
          </ContextMenuContent>
        </ContextMenu.Portal>
      </ContextMenu>
    </Layer>
  ));
  fireEvent.contextMenu(
    screen.getByRole('button', { name: 'Layered actions' })
  );
  const rootDepth = () =>
    screen
      .getByRole('menuitem', { name: 'More actions' })
      .closest('[data-layer]')
      ?.getAttribute('data-depth');
  const childDepth = () =>
    screen
      .getByRole('menuitem', { name: 'Nested action' })
      .closest('[data-layer]')
      ?.getAttribute('data-depth');
  await waitFor(() => expect(rootDepth()).toBe('4'));
  expect(childDepth()).toBe('4');
  setDepth(0);
  await waitFor(() => expect(rootDepth()).toBe('1'));
  expect(childDepth()).toBe('2');
  setOverride(2);
  await waitFor(() => expect(rootDepth()).toBe('2'));
  expect(childDepth()).toBe('3');
});

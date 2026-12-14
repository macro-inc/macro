import { ContextMenu } from '@kobalte/core/context-menu';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { Portal } from 'solid-js/web';
import { afterEach, expect, it } from 'vitest';
import {
  ContextMenuContent,
  ContextMenuTrigger,
  MenuItem,
} from './ContextMenu';

afterEach(cleanup);

it('opens for the trigger’s own content but not for portaled descendants', async () => {
  render(() => (
    <ContextMenu>
      <ContextMenuTrigger>
        <span>Row</span>
        <Portal>
          <button type="button">Editor</button>
        </Portal>
      </ContextMenuTrigger>
      <ContextMenu.Portal>
        <ContextMenuContent>
          <MenuItem text="Rename" />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  ));

  // A portaled editor keeps the browser's own menu.
  expect(fireEvent.contextMenu(screen.getByText('Editor'))).toBe(true);
  expect(screen.queryByRole('menu')).toBeNull();

  expect(fireEvent.contextMenu(screen.getByText('Row'))).toBe(false);
  expect(await screen.findByRole('menuitem', { name: 'Rename' })).toBeTruthy();
});

const DEFAULT_CAP =
  'max-h-[min(20rem,var(--kb-popper-content-available-height,100dvh))]';

async function openMenu(menuClass?: string) {
  render(() => (
    <ContextMenu>
      <ContextMenuTrigger>
        <span>Row</span>
      </ContextMenuTrigger>
      <ContextMenu.Portal>
        <ContextMenuContent class={menuClass}>
          <MenuItem text="Rename" />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  ));
  fireEvent.contextMenu(screen.getByText('Row'));
  return (await screen.findByRole('menu')).className.split(' ');
}

it('caps a menu at 20rem or the room it has by default', async () => {
  const classes = await openMenu();
  expect(classes.filter((name) => name.startsWith('max-h-'))).toEqual([
    DEFAULT_CAP,
  ]);
});

it('lets a caller’s max-h class replace the default cap', async () => {
  const classes = await openMenu('max-h-96');
  expect(classes.filter((name) => name.startsWith('max-h-'))).toEqual([
    'max-h-96',
  ]);
});

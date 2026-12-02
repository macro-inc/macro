/**
 * @vitest-environment jsdom
 */

import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RoutineSuggestionsDialog } from '../components/routine-suggestions-dialog';
import { createDialogFocusReturn } from './dialog-focus-return';

const mocks = vi.hoisted(() => ({ returnFocus: vi.fn() }));

vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({ returnFocus: mocks.returnFocus }),
}));

beforeEach(() => {
  vi.stubGlobal('scrollTo', () => {});
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  setActiveScope('global');
  mocks.returnFocus.mockReset();
  vi.unstubAllGlobals();
});

// The hotkey engine tracks held keys, so every press is released.
function press(key: string) {
  const target = document.activeElement ?? document.body;
  fireEvent.keyDown(target, { key });
  fireEvent.keyUp(target, { key });
}

/**
 * jsdom runs no animations and names none, so the dialog and its scrim wait
 * for exit animations that never end; end them, as a browser does.
 */
function finishExitAnimations() {
  for (const element of document.querySelectorAll('[data-closed]')) {
    const end = new Event('animationend');
    Object.defineProperty(end, 'animationName', { value: '' });
    element.dispatchEvent(end);
  }
}

/**
 * A view's split, with a key on its scope and the suggestions card in its
 * sidebar, over the real hotkey engine. The card opens the dialog from
 * state, as the sidebar's does, and See all routines leaves for a routine.
 */
function Harness(props: { onMove: () => void }) {
  useHotKeyRoot();
  attachGlobalDOMScope(document.body);
  const [attachSplit, splitScope] = useHotkeyDOMScope('split');
  registerHotkey({
    scopeId: splitScope,
    hotkey: 'j',
    description: 'Move down',
    keyDownHandler: () => {
      props.onMove();
      return true;
    },
  });
  const [open, setOpen] = createSignal(false);
  const focusReturn = createDialogFocusReturn();
  return (
    <>
      <div ref={attachSplit} tabIndex={-1}>
        <button
          type="button"
          onClick={(event) => {
            focusReturn.opened(event.currentTarget);
            setOpen(true);
          }}
        >
          Routines for you
        </button>
      </div>
      <RoutineSuggestionsDialog
        open={open()}
        onOpenChange={setOpen}
        title="Routines for Email"
        description="Routines that handle your mail."
        generating={false}
        onSeeAll={() => {
          focusReturn.leave();
          setOpen(false);
        }}
        onCloseAutoFocus={focusReturn.onCloseAutoFocus}
      >
        <p>Suggestions</p>
      </RoutineSuggestionsDialog>
    </>
  );
}

async function openDialog() {
  const card = screen.getByRole('button', { name: 'Routines for you' });
  card.focus();
  fireEvent.click(card);
  const dialog = await screen.findByRole('dialog');
  await waitFor(() =>
    expect(dialog.contains(document.activeElement)).toBe(true)
  );
  return { card, dialog };
}

it("gives the card's split its keys back once the dialog is dismissed", async () => {
  const onMove = vi.fn();
  render(() => <Harness onMove={onMove} />);
  const { card, dialog } = await openDialog();

  // The open dialog keeps the view's keys to itself.
  press('j');
  expect(onMove).not.toHaveBeenCalled();

  press('Escape');
  await waitFor(() => expect(dialog.hasAttribute('data-closed')).toBe(true));
  finishExitAnimations();
  await waitFor(() => expect(document.activeElement).toBe(card));

  press('j');
  expect(onMove).toHaveBeenCalledTimes(1);
  expect(mocks.returnFocus).not.toHaveBeenCalled();
});

it('hands focus to the active split after leaving for a routine', async () => {
  render(() => <Harness onMove={() => {}} />);
  const { card, dialog } = await openDialog();

  fireEvent.click(screen.getByRole('button', { name: /all routines/i }));
  await waitFor(() => expect(dialog.hasAttribute('data-closed')).toBe(true));
  finishExitAnimations();

  await waitFor(() => expect(mocks.returnFocus).toHaveBeenCalledTimes(1));
  expect(document.activeElement).not.toBe(card);
});

/**
 * Runs the shortcut table (`core/shortcuts.ts`): registered with the app's
 * hotkey system on the editor's scope, and dispatched from the editor's own
 * key handlers where that system does not reach it (touch devices, where an
 * iPad's hardware keyboard still needs them, or before the scope is active).
 */

import { IS_MAC } from '@core/constant/isMac';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { hotkeyRootActive } from '@core/hotkey/state';
import type { ValidHotkey } from '@core/hotkey/types';
import {
  getKeyString,
  isScopeInActiveBranch,
  normalizeEventKeyPress,
} from '@core/hotkey/utils';
import {
  type PptxShortcut,
  type PptxShortcutId,
  pptxShortcuts,
} from '../core/shortcuts';

/** Runs a shortcut; false when it does not apply, so the key goes on. */
export type PptxShortcutHandlers = Record<PptxShortcutId, () => boolean>;

/** The hotkey string for a key event, built as the hotkey root builds it. */
export function eventHotkey(event: KeyboardEvent, mac = IS_MAC): string {
  const keys = new Set<string>();
  if (event.ctrlKey) keys.add(mac ? 'ctrl' : 'cmd');
  if (event.altKey) keys.add('opt');
  if (event.shiftKey) keys.add('shift');
  if (event.metaKey && mac) keys.add('cmd');
  keys.add(normalizeEventKeyPress(event));
  return getKeyString(keys);
}

export function createPptxShortcuts(options: {
  scopeId: string;
  handlers: PptxShortcutHandlers;
  /**
   * Whether the editor takes this key now (not while presenting, not in
   * other fields). No event: run from the command palette.
   */
  allowed: (event?: KeyboardEvent) => boolean;
}) {
  const table = pptxShortcuts(IS_MAC);
  const run = (shortcut: PptxShortcut, event?: KeyboardEvent) =>
    !event?.isComposing &&
    options.allowed(event) &&
    options.handlers[shortcut.id]();

  // Registered under the caller's owner, which disposes them.
  for (const shortcut of table)
    registerHotkey({
      scopeId: options.scopeId,
      hotkey: shortcut.keys,
      description: shortcut.description,
      // Several entries share a key (Cmd+Up nudges a shape, or moves the
      // slide when nothing is selected); each runs only where it applies.
      registrationType: 'add',
      runWithInputFocused: true,
      keyDownHandler: (event) => run(shortcut, event),
    });

  /**
   * For the editor's own key handlers: true when a shortcut took the key.
   * The hotkey root has already offered the key when it listens and the
   * editor's scope is active; the editor runs the table when no root
   * listens (touch) or the scope is not active (the page itself has focus,
   * as after the deck opens or a menu closes).
   */
  const dispatch = (event: KeyboardEvent): boolean => {
    if (hotkeyRootActive() && isScopeInActiveBranch(options.scopeId))
      return false;
    const pressed = eventHotkey(event) as ValidHotkey;
    return table.some(
      (shortcut) => shortcut.keys.includes(pressed) && run(shortcut, event)
    );
  };
  return { dispatch };
}

import { desktopAction } from '../computer.ts';
import type { Guard, ToolCall } from '../guard.ts';

/**
 * The desktop server's setup tools change the desktop's settings (GNOME's
 * accessibility key, a GNOME Shell extension). The agent's computer sets its
 * desktop up itself, X11 under Openbox with accessibility on, so they are
 * never needed there and only change what the image decided.
 */
const setupActions: ReadonlySet<string> = new Set([
  'setup_accessibility',
  'setup_window_targeting',
]);

export const desktopSetupReason =
  'your computer sets its desktop up itself: its accessibility and windows already work, so use the other desktop tools';

/** Why this call is refused, or undefined if it isn't a desktop setup tool. */
export const changesDesktopSetup = ({ tool }: ToolCall): string | undefined => {
  const action = desktopAction(tool);
  return action !== undefined && setupActions.has(action)
    ? desktopSetupReason
    : undefined;
};

export const desktopSetup: Guard = {
  name: 'desktop-setup',
  check: changesDesktopSetup,
};

/**
 * The `ui_command` frame an agent's program sends to the person who prompted
 * it (`macro.ui.open`), and what this tab does with it.
 *
 * The connection gateway delivers a frame to every connection the person has
 * open. A tab applies it only when it names this tab and this person, and
 * only for a single pane on a route agents may open, checked against the
 * tab's own route table whatever the server already checked.
 */

import type { SplitLocation, SplitRoutesManifest } from '@app/lib/split-router';
import { z } from 'zod';
import { navigableAppPath } from './navigable-routes';

export const UI_COMMAND_MESSAGE = 'ui_command';

export const uiCommandFrameSchema = z.object({
  commandId: z.string().min(1),
  userId: z.string().min(1),
  clientId: z.string().min(1),
  sessionId: z.string().min(1),
  agentName: z.string(),
  kind: z.literal('open'),
  path: z.string(),
  placement: z.enum(['beside-agent', 'new']),
});

export type UiCommandFrame = z.infer<typeof uiCommandFrameSchema>;

/** Who this tab is: its signed-in person and its own tab id. */
export type UiCommandRecipient = {
  userId: string;
  clientId: string;
};

export type UiCommandDecision =
  /** Not for this tab; another tab or device applies it, or nobody does. */
  | { kind: 'ignore' }
  /** For this tab, but not a path agents may open. */
  | { kind: 'refuse' }
  | {
      kind: 'open';
      frame: UiCommandFrame;
      location: SplitLocation;
      route: string;
    };

/**
 * What this tab does with a frame: ignore one meant for another tab or
 * person, refuse a path agents may not open, or open a location in a new
 * pane, checked by `navigableAppPath`.
 */
export function decideUiCommand(
  routes: SplitRoutesManifest,
  recipient: UiCommandRecipient,
  payload: unknown
): UiCommandDecision {
  const parsed = uiCommandFrameSchema.safeParse(payload);
  if (!parsed.success) return { kind: 'ignore' };

  const frame = parsed.data;
  const forThisTab =
    frame.userId === recipient.userId && frame.clientId === recipient.clientId;
  if (!forThisTab) return { kind: 'ignore' };
  const opened = navigableAppPath(routes, frame.path);
  if (!opened) return { kind: 'refuse' };

  return { kind: 'open', frame, ...opened };
}

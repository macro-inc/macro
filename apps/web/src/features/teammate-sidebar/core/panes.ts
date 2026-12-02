import { z } from 'zod';

/** The sidebar's panes, in the order the switcher lists them. */
export const TEAMMATE_PANES = [
  'tasks',
  'activity',
  'computer',
  'costs',
  'mail',
  'access',
] as const;

export type TeammatePane = (typeof TEAMMATE_PANES)[number];

export const teammatePaneSchema = z.enum(TEAMMATE_PANES);

/** A stored pane a newer or older build wrote reads as the first pane. */
export function parseTeammatePane(value: unknown): TeammatePane {
  const parsed = teammatePaneSchema.safeParse(value);
  return parsed.success ? parsed.data : TEAMMATE_PANES[0];
}

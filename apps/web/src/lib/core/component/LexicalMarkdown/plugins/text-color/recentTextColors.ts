/**
 * @file The colors a person applied most recently, per person and per device,
 * for the color menu's "Last used" row and the apply-last-color shortcut. A
 * viewing preference, so it never enters the document.
 */
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { TEXT_COLORS } from '@macro-inc/lexical-core';
import { z } from 'zod';
import type { TextColorChoice } from './textColor';

const STORAGE = createUserScopedStorage('macro:md-recent-text-colors');

const MAX_RECENT = 5;

/** Until a color is applied, the shortcut tints the background yellow. */
const FIRST_COLOR: TextColorChoice = { kind: 'background', color: 'yellow' };

const RECENT_SCHEMA = z.array(
  z.object({
    kind: z.enum(['text', 'background']),
    color: z.enum(TEXT_COLORS),
  })
);

type RecentTextColor = z.infer<typeof RECENT_SCHEMA>[number];

export function readRecentTextColors(userId: string): RecentTextColor[] {
  const raw = STORAGE.read(userId);
  if (!raw) return [];
  try {
    const parsed = RECENT_SCHEMA.safeParse(JSON.parse(raw));
    return parsed.success ? parsed.data.slice(0, MAX_RECENT) : [];
  } catch {
    return [];
  }
}

export function lastTextColor(userId: string | undefined): TextColorChoice {
  if (!userId) return FIRST_COLOR;
  return readRecentTextColors(userId)[0] ?? FIRST_COLOR;
}

/** Moves a color to the front of the recent list; Default is not recorded. */
export function rememberTextColor(userId: string, choice: TextColorChoice) {
  const { kind, color } = choice;
  if (color === null) return;

  const others = readRecentTextColors(userId).filter(
    (recent) => recent.kind !== kind || recent.color !== color
  );
  const recent = [{ kind, color }, ...others].slice(0, MAX_RECENT);
  STORAGE.write(userId, JSON.stringify(recent));
}

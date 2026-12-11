export type OverflowableActionId =
  | 'create-task'
  | 'chat'
  | 'copy-link'
  | 'copy-message-text'
  | 'edit'
  | 'delete';

export type HoverMenuLayout = {
  overflow: ReadonlySet<OverflowableActionId>;
  quickReactions: number;
  timestamp: boolean;
};

const COPY_EDIT_DELETE: readonly OverflowableActionId[] = [
  'copy-link',
  'copy-message-text',
  'edit',
  'delete',
];
const COMPOSE: readonly OverflowableActionId[] = ['create-task', 'chat'];

export const COLLAPSED_QUICK_REACTIONS = 1;
export const MAX_HOVER_MENU_LEVEL = 4;

/**
 * Each level gives up one more thing than the one before: copy and edit
 * actions, then task and chat, then all but one quick reaction, then the time.
 * Reply and the reaction picker never collapse.
 */
export function hoverMenuLayout(
  level: number,
  quickReactions: number
): HoverMenuLayout {
  const overflow = new Set<OverflowableActionId>();
  if (level >= 1) for (const id of COPY_EDIT_DELETE) overflow.add(id);
  if (level >= 2) for (const id of COMPOSE) overflow.add(id);
  return {
    overflow,
    quickReactions:
      level >= 3
        ? Math.min(quickReactions, COLLAPSED_QUICK_REACTIONS)
        : quickReactions,
    timestamp: level < 4,
  };
}

/** The lowest level whose measured width fits, or the last level if none does. */
export function fitHoverMenuLevel(
  measure: (level: number) => number,
  available: number
): number {
  for (let level = 0; level < MAX_HOVER_MENU_LEVEL; level++) {
    if (measure(level) <= available) return level;
  }
  return MAX_HOVER_MENU_LEVEL;
}

/** How many closed tabs Cmd+Shift+T can walk back through. */
export const MAX_CLOSED_TABS = 20;

/** What a closed tab needs to come back where it was. */
export type ClosedTab = {
  readonly url: string;
  readonly title: string | undefined;
  readonly name: string | undefined;
  readonly paneCount: number;
  /** Its position in the strip when it closed. */
  readonly index: number;
};

/**
 * The window's recently closed tabs, newest last, kept for this session only.
 * Past `limit` the oldest are forgotten.
 */
export function createClosedTabHistory(limit = MAX_CLOSED_TABS) {
  const closed: ClosedTab[] = [];

  return {
    push(tab: ClosedTab): void {
      closed.push(tab);
      if (closed.length > limit) closed.splice(0, closed.length - limit);
    },

    /**
     * Takes the most recently closed tab that `canRestore` accepts, dropping
     * newer ones it refuses, since they can never come back either.
     */
    pop(canRestore: (tab: ClosedTab) => boolean): ClosedTab | undefined {
      for (let tab = closed.pop(); tab; tab = closed.pop()) {
        if (canRestore(tab)) return tab;
      }
      return undefined;
    },

    size: (): number => closed.length,
  };
}

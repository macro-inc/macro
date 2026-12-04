import type { Action } from './types';

/** The slash-menu entries this editor offers, in their listed order. */
export function availableActions(
  actions: readonly Action[],
  options: {
    databasesEnabled: boolean;
    promptBlocksEnabled: boolean;
    /** `enable-artifacts` is on and the editor's host nests artifacts. */
    artifactsEnabled: boolean;
    ignoreActionIds?: readonly string[];
    hasNodes: (dependencies: NonNullable<Action['dependencies']>) => boolean;
  }
): Action[] {
  return actions.filter((action) => {
    if (
      (action.id === 'database-query' || action.id === 'database') &&
      !options.databasesEnabled
    )
      return false;
    if (action.id === 'prompt' && !options.promptBlocksEnabled) return false;
    if (action.id === 'artifact' && !options.artifactsEnabled) return false;
    if (options.ignoreActionIds?.includes(action.id)) return false;
    const { dependencies } = action;
    if (dependencies === undefined || dependencies.length === 0) return true;
    return options.hasNodes(dependencies);
  });
}

import type { QueryKey } from '@tanstack/solid-query';

/**
 * Whether a list's GraphQL Soup input admits only active (unseen or seen)
 * items, and accepts an item arriving in `incomingState`. A negated subtree
 * is no witness, and an OR excludes done items only when every branch does.
 */
export function soupQueryExcludesDone(
  key: QueryKey,
  incomingState?: 'unseen' | 'seen'
): boolean {
  type Match = { excludesDone: boolean; acceptsIncoming: boolean };
  const unknown: Match = { excludesDone: false, acceptsIncoming: true };
  const combine = (parts: Match[], or = false): Match => ({
    excludesDone:
      parts.length > 0 &&
      (or
        ? parts.every((p) => p.excludesDone)
        : parts.some((p) => p.excludesDone)),
    acceptsIncoming: or
      ? parts.some((p) => p.acceptsIncoming)
      : parts.every((p) => p.acceptsIncoming),
  });
  const state = (value: string): Match => ({
    excludesDone: value === 'unseen' || value === 'seen',
    acceptsIncoming: incomingState === undefined || value === incomingState,
  });
  const inspect = (value: unknown): Match => {
    if (!value || typeof value !== 'object') return unknown;
    if (Array.isArray(value)) return combine(value.map(inspect));
    const node = value as Record<string, unknown>;
    // No safe positive witness can be inferred from a negated subtree.
    if ('not' in node) return unknown;
    if ('or' in node) {
      const branches = node.or as { left?: unknown; right?: unknown } | null;
      return branches
        ? combine([inspect(branches.left), inspect(branches.right)], true)
        : unknown;
    }
    if ('literal' in node) {
      const leaf = node.literal as Record<string, unknown> | null;
      const notificationState = leaf?.notificationState;
      return typeof notificationState === 'string'
        ? state(notificationState.toLowerCase())
        : unknown;
    }
    // The inbox scopes mail to undone threads, and is a witness rather than
    // a terminal node: every sibling state constraint must also accept the
    // arriving state.
    const matches: Match[] = [];
    if (node.emailView === 'INBOX') {
      matches.push({ excludesDone: true, acceptsIncoming: true });
    }
    for (const [field, child] of Object.entries(node)) {
      if (field !== 'emailView') matches.push(inspect(child));
    }
    return combine(matches);
  };
  const result = inspect(key);
  return result.excludesDone && result.acceptsIncoming;
}

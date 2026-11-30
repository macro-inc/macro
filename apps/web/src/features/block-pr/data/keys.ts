export function prForeignEntityQueryKey(id: string): string[] {
  return ['github-pr', 'foreign-entity', id];
}

export function prMergeabilityQueryKey(id: string) {
  return ['github-pr', 'mergeability', id] as const;
}

export function prMergeOptionsQueryKey(id: string) {
  return ['github-pr', 'merge-options', id] as const;
}

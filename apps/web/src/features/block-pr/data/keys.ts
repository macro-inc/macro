export function prMergeabilityQueryKey(id: string) {
  return ['github-pr', 'mergeability', id] as const;
}

export function prMergeabilityQueryKey(id: string) {
  return ['github-pr', 'mergeability', id] as const;
}

export function prMergeOptionsQueryKey(id: string) {
  return ['github-pr', 'merge-options', id] as const;
}

export function prSourceContextQueryKey(id: string) {
  return ['github-pr', 'source-context', id] as const;
}

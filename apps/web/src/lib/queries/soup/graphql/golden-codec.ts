/**
 * JSON for golden fixtures that keeps what `toStrictEqual` tells apart: a key
 * set to `undefined`, a `Date`, and a non-finite number. Functions have no
 * JSON form, so encoding one throws.
 */
export function encodeGolden(value: unknown): unknown {
  if (value === undefined) return { $undefined: true };
  if (value instanceof Date) return { $date: value.toISOString() };
  if (typeof value === 'number' && !Number.isFinite(value))
    return { $number: String(value) };
  if (typeof value === 'function' || typeof value === 'symbol')
    throw new Error(`a golden cannot hold a ${typeof value}`);
  if (Array.isArray(value)) return value.map(encodeGolden);
  if (value && typeof value === 'object')
    return Object.fromEntries(
      Object.entries(value).map(([key, entry]) => [key, encodeGolden(entry)])
    );
  return value;
}

/** The value `encodeGolden` encoded. */
export function decodeGolden(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(decodeGolden);
  if (!value || typeof value !== 'object') return value;
  const entries = Object.entries(value);
  const [tag, tagged] = entries[0] ?? [];
  if (entries.length === 1) {
    if (tag === '$undefined') return undefined;
    if (tag === '$date') return new Date(String(tagged));
    if (tag === '$number') return Number(tagged);
  }
  return Object.fromEntries(
    entries.map(([key, entry]) => [key, decodeGolden(entry)])
  );
}

/**
 * A golden file's text: its header fields, then one encoded case per line
 * under each group, so a re-recording diffs case by case.
 */
export function goldenFileText(
  header: Record<string, unknown>,
  groups: Record<string, unknown[]>
): string {
  const head = JSON.stringify(header).slice(0, -1);
  const body = Object.entries(groups)
    .map(
      ([name, cases]) =>
        `${JSON.stringify(name)}:[\n${cases
          .map((entry) => JSON.stringify(encodeGolden(entry)))
          .join(',\n')}\n]`
    )
    .join(',\n');
  return `${head},"groups":{\n${body}\n}}\n`;
}

/** The groups `goldenFileText` wrote, decoded. */
export function readGoldenGroups<T>(text: string): {
  header: Record<string, unknown>;
  groups: Record<string, T[]>;
} {
  const { groups, ...header } = JSON.parse(text) as {
    groups: Record<string, unknown[]>;
  };
  return {
    header,
    groups: Object.fromEntries(
      Object.entries(groups).map(([name, cases]) => [
        name,
        cases.map((entry) => decodeGolden(entry) as T),
      ])
    ),
  };
}

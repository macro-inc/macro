/**
 * The channel name a query asks for when it is written the way Macro writes
 * channels (`#launch`, as `in:#` and the channel header do), or undefined.
 * `#` alone asks for channels with no name yet, so it lists recent ones.
 */
export function channelNameQuery(query: string): string | undefined {
  const text = query.trimStart();
  if (!text.startsWith('#')) return undefined;
  return text.slice(1);
}

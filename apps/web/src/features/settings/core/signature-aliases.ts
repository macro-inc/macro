type Address = { email_address: string };

/**
 * The send-as aliases Settings lists under an inbox, lower case and sorted.
 * Until the inbox's aliases load, or when their lookup fails, the aliases with
 * a saved signature stay listed so they can still be edited or cleared.
 */
export function signatureAliases(
  inboxEmail: string,
  sendAs: readonly Address[] | null | undefined,
  saved: readonly Address[] | null | undefined
): string[] {
  const own = inboxEmail.toLowerCase();
  const addresses = (sendAs ?? saved ?? [])
    .map((alias) => alias.email_address.toLowerCase())
    .filter((address) => address !== own);
  return [...new Set(addresses)].sort();
}

/** An alias's own saved signature; empty when it sends the inbox's. */
export function aliasSignature(
  saved: readonly (Address & { signature: string })[] | null | undefined,
  alias: string
): string {
  return (
    saved?.find((entry) => entry.email_address.toLowerCase() === alias)
      ?.signature ?? ''
  );
}

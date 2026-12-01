import { emailToId } from '@core/user';
import type { IUser } from '@core/user/types';
import { debouncedDependent } from '@core/util/debounce';
import { useMacroAccountQuery } from '@queries/auth/macro-account';
import * as EmailValidator from 'email-validator';
import { type Accessor, createMemo } from 'solid-js';

/** Who a complete typed address that nobody listed names. */
export type TypedAddress =
  | { t: 'pending'; address: string }
  | { t: 'account'; user: IUser }
  | { t: 'no-account'; address: string }
  | { t: 'failed'; address: string };

const LOOKUP_DEBOUNCE_MS = 250;

/** The typed text as a whole address, lowercased; undefined for any other
 * text, a partial address included. */
export function completeAddress(text: string): string | undefined {
  const address = text.trim();
  return EmailValidator.validate(address) ? address.toLowerCase() : undefined;
}

/**
 * Looks up the Macro account of a complete address the picker does not list.
 * A complete address is an identity, so it names that exact person wherever
 * they are; names and partial addresses search only the listed people.
 */
export function createAddressLookup(options: {
  enabled: Accessor<boolean>;
  text: Accessor<string>;
  listed: (address: string) => boolean;
}): Accessor<TypedAddress | undefined> {
  const unlisted = () => {
    if (!options.enabled()) return undefined;
    const address = completeAddress(options.text());
    return address && !options.listed(address) ? address : undefined;
  };
  const settled = debouncedDependent(unlisted, LOOKUP_DEBOUNCE_MS);
  const account = useMacroAccountQuery(() => {
    const address = settled();
    return address && address === unlisted() ? emailToId(address) : undefined;
  });

  return createMemo((): TypedAddress | undefined => {
    const address = unlisted();
    if (!address) return undefined;
    if (settled() !== address || account.isPending) {
      return { t: 'pending', address };
    }
    if (account.isError) return { t: 'failed', address };

    const found = account.data;
    if (!found) return { t: 'no-account', address };
    return {
      t: 'account',
      user: { id: found.id, email: address, name: found.name || address },
    };
  });
}

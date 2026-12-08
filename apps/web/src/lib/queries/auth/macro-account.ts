import { throwOnErr } from '@core/util/result';
import { authServiceClient } from '@service-auth/client';
import type { UserName } from '@service-auth/generated/schemas/userName';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { authKeys } from './keys';

/** A person's Macro account, found by their exact user ID. */
export type MacroAccount = { id: string; name: string };

const ACCOUNT_STALE_MS = 60_000;

function accountName(user: UserName): string {
  return [user.first_name, user.last_name]
    .filter((part) => part && part !== 'N/A')
    .join(' ');
}

function macroAccountQueryOptions(userId: string) {
  return queryOptions({
    queryKey: authKeys.macroAccount(userId).queryKey,
    queryFn: async (): Promise<MacroAccount | null> => {
      const { names } = await throwOnErr(() =>
        authServiceClient.getUserNames({ user_ids: [userId] })
      );
      // Names come back only for people with an account; agents have no
      // address anyone would type.
      const account = names.find(
        (user) => user.id.toLowerCase() === userId && !user.is_agent
      );
      return account ? { id: userId, name: accountName(account) } : null;
    },
    staleTime: ACCOUNT_STALE_MS,
  });
}

/**
 * The Macro account a lowercase user ID belongs to, `null` when nobody has
 * one; disabled while `userId` is undefined.
 */
export function useMacroAccountQuery(userId: Accessor<string | undefined>) {
  return useQuery(() => ({
    ...macroAccountQueryOptions(userId() ?? ''),
    enabled: userId() !== undefined,
  }));
}

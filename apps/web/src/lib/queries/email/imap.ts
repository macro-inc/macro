import { fireAndForget } from '@core/util/fireAndForget';
import { type ResultError, throwOnErr } from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { emailClient } from '@service-email/client';
import type {
  ImapMailboxSettings,
  UpdateImapMailboxSettings,
} from '@service-email/generated/schemas';
import { isImapRefusalCode } from '@service-email/imap-refusal-code';
import { useMutation } from '@tanstack/solid-query';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
  type QueryAccount,
} from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { emailKeys } from './keys';
import { refreshMailAccounts } from './mail-accounts';

export function imapRefusalCode(errors: readonly ResultError<string>[]) {
  return errors.map(({ code }) => code).find(isImapRefusalCode);
}

/**
 * Discovery and connect are one-shot requests the setup dialog owns: keeping
 * them out of the query and mutation caches keeps passwords and unconfirmed
 * server details in the open dialog. Each caller passes its cancellation
 * signal and interaction span.
 */
export const {
  imapDiscover,
  imapConnect,
  getImapMailboxSettings,
  updateImapMailboxSettings,
} = emailClient;

/** An IMAP inbox's saved servers, folder settings and sender name; no secret. */
export function imapMailboxSettingsQueryOptions(
  account: QueryAccount | undefined,
  linkId: string
) {
  return {
    queryKey: emailKeys.imapSettings(account?.userId, linkId).queryKey,
    queryFn: async ({ signal }: { signal: AbortSignal }) => {
      assertQueryAccount(account);
      const settings = await throwOnErr(() =>
        emailClient.getImapMailboxSettings(linkId, signal)
      );
      assertQueryAccount(account);
      return settings;
    },
    enabled: !!account,
    retry: false,
  };
}

type SaveImapSettingsVars = {
  linkId: string;
  change: UpdateImapMailboxSettings;
  span: Span;
};

/**
 * Saves a partial edit: folder settings at the revision they were read at,
 * the sender name as given. The response is the new canonical settings; a
 * refusal leaves the cache for the caller to reload.
 */
export function useSaveImapMailboxSettingsMutation() {
  const account = useQueryAccount();
  return useMutation(() => ({
    meta: { queryAccount: account() },
    mutationFn: async (
      { linkId, change, span }: SaveImapSettingsVars,
      context
    ): Promise<ImapMailboxSettings> => {
      assertQueryAccount(mutationQueryAccount(context));
      return throwOnErr(() =>
        emailClient.updateImapMailboxSettings(
          linkId,
          change,
          new AbortController().signal,
          span
        )
      );
    },
    onSuccess: (settings, { linkId, span }, _result, context) => {
      const owner = mutationQueryAccount(context);
      if (!isCurrentQueryAccount(owner)) return;
      queryClient.setQueryData(
        emailKeys.imapSettings(owner.userId, linkId).queryKey,
        settings
      );
      // The From selector reads the name from the mail accounts catalog.
      fireAndForget(refreshMailAccounts(span), 'imap-refresh-mail-accounts');
    },
  }));
}

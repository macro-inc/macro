import {
  useChannelDirectory,
  useDmActivityByUserId,
} from '@core/context/channels';
import { recipientEntityMapper } from '@core/user/combinedRecipient';
import { useIsConnectedSecondaryInbox } from '@core/user/inboxOnly';
import type {
  RecipientSource,
  RecipientSourceInput,
} from '@core/user/recipient-source';
import {
  isMessageDestinationChannel,
  toChannelListItem,
} from '@queries/channel/directory-core';
import { useEmailRecipientScores } from '@queries/email/recipient-scores';
import { createMemo } from 'solid-js';
import { useTeammateIds } from '../team/roster';
import { createContactRecipientSource } from './recipient-window';
import { useContactDirectoryScope } from './use-directory';

export function useContactRecipientSource(
  input: RecipientSourceInput
): RecipientSource<'user'> {
  return createContactRecipientSource(
    useContactDirectoryScope(),
    input,
    useIsConnectedSecondaryInbox(),
    undefined,
    useTeammateIds(input.enabled)
  );
}

/** Email recipient source (`affinityProfile: 'email'`, `matchLocalPart: true`).
 * Blends sent-mail correspondence (4x) and Macro activity across the unified
 * 3-band people ranking in policy 9, with server-fallback parity when the cache
 * is absent. Automated senders are hidden in compose/reply/forward/universal
 * pickers and shown when `options.excludeAutomated` is `false` (Mail search). */
export function useEmailRecipientSource(
  input: RecipientSourceInput,
  options?: { excludeAutomated?: boolean }
): RecipientSource<'user'> {
  return createContactRecipientSource(
    useContactDirectoryScope(),
    input,
    useIsConnectedSecondaryInbox(),
    undefined,
    useTeammateIds(input.enabled),
    {
      affinityProfile: 'email',
      matchLocalPart: true,
      excludeAutomated: options?.excludeAutomated ?? true,
      directMessages: useDmActivityByUserId(),
      emailScores: useEmailRecipientScores(input.enabled),
    }
  );
}

/** Channels remain their existing scoped source; personal contacts never form a catalog. */
export function useCombinedRecipientSource(
  input: RecipientSourceInput
): RecipientSource<'user' | 'channel'> {
  const people = useContactRecipientSource(input);
  const { channels } = useChannelDirectory();
  const groups = createMemo(() =>
    input.enabled()
      ? channels()
          .filter(isMessageDestinationChannel)
          .map((channel) =>
            recipientEntityMapper('channel')(toChannelListItem(channel))
          )
      : []
  );
  return {
    ...people,
    items: createMemo(() => [...people.items(), ...groups()]),
  };
}

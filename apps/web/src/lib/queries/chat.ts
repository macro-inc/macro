import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { cognitionApiServiceClient } from '@service-cognition/client';
import { createConnectionWebsocketEffect } from '@service-connection/websocket';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import { queryClient } from './client';
import { chatDataQueryKey } from './cognition/keys';
import { historyKeys } from './history/keys';
import { invalidatePreview } from './preview';
import { refreshActiveGraphqlSoupQueries } from './soup/graphql/active-queries';
import {
  graphqlExprExcludes,
  soupInitialOf,
  soupInputFilters,
} from './soup/graphql/input-readers';
import { soupKeys } from './soup/keys';

const CHAT_STALE_TIME = 30 * 1000;
const CHAT_RENAMED_MESSAGE_TYPE = 'chat_renamed';
const NIL_UUID = '00000000-0000-0000-0000-000000000000';

type ChatRenamedMessage = {
  type: typeof CHAT_RENAMED_MESSAGE_TYPE;
  chat_id: string;
  name: string;
};

function chatQueryOptions(id: string | undefined) {
  return queryOptions({
    queryKey: ['chat', id],
    queryFn: () =>
      throwOnErr(() => cognitionApiServiceClient.getChat({ chat_id: id! })),
    staleTime: CHAT_STALE_TIME,
    enabled: !!id,
  });
}

export function useChatQuery(chatId: () => string | undefined) {
  return useQuery(() => chatQueryOptions(chatId()));
}

/** Whether a registered Soup list can contain chats: a positive nil chat ID
 * proves its chat filter selects nothing. Readers without a list input
 * (unread presence, channel reads) never show a chat's name. */
function inputCanIncludeChats(input: unknown): boolean {
  return (
    soupInitialOf(input) !== undefined &&
    !graphqlExprExcludes(
      soupInputFilters(input)?.chatFilter,
      (literal) => literal.chatId === NIL_UUID
    )
  );
}

/**
 * A chat was renamed, by its owner or by its automatic title. Only readers of
 * its name read again: the chat, its data, its preview and open searches,
 * whose results carry their own titles. The Soup patch renames it in the
 * GraphQL cache, so only lists the cache does not keep and that can hold a
 * chat read again; without a live cache that is every such list, plus the
 * REST history and recently viewed lists the cache otherwise replaces.
 */
function refreshRenamedChat(chatId: string) {
  queryClient.invalidateQueries({ queryKey: ['chat', chatId] });
  queryClient.invalidateQueries({ queryKey: chatDataQueryKey(chatId) });
  queryClient.invalidateQueries({ queryKey: soupKeys.search._def });
  fireAndForget(invalidatePreview(chatId), 'chat-rename-sync');
  fireAndForget(
    refreshActiveGraphqlSoupQueries({
      unmaintainedOnly: true,
      where: inputCanIncludeChats,
    }),
    'chat-rename-sync'
  );
  const host = getGraphqlSoupCacheHost();
  if (host && !host.disabled) return;
  queryClient.invalidateQueries({ queryKey: historyKeys.list.queryKey });
  queryClient.invalidateQueries({ queryKey: soupKeys.recentlyViewed._def });
}

export function useChatRenameWebsocketSync() {
  createConnectionWebsocketEffect((message) => {
    if (message.type !== CHAT_RENAMED_MESSAGE_TYPE) return;

    let data: ChatRenamedMessage;
    try {
      data = JSON.parse(message.data);
    } catch {
      console.error('unparsable chat rename payload', message);
      return;
    }

    if (data.type !== CHAT_RENAMED_MESSAGE_TYPE || !data.chat_id) return;

    refreshRenamedChat(data.chat_id);
  });
}

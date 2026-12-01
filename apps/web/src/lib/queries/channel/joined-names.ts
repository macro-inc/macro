import { Telemetry } from '@macro-inc/observability';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { type QueryClient, queryOptions } from '@tanstack/solid-query';
import { ResultAsync } from 'neverthrow';
import { walkCurrentJoinedChannels } from './directory';
import { channelKeys } from './keys';

/** A joined channel by the name the viewer sees (a DM by the other person). */
export type JoinedChannelName = { id: string; name: string | null };

/**
 * Every joined channel's name, read from the network now, for naming channels
 * while the directory loads: on a new device the cache sync can take a minute
 * or more. One read per account and login (login resets the key) and per
 * stretch of loading (`resetJoinedChannelNames`), kept only while a reader
 * asks. A failed read is read again when a reader asks anew (another Search,
 * or coming back online), never in a retry loop.
 */
export function joinedChannelNamesQueryOptions(userId: string) {
  return queryOptions({
    queryKey: channelKeys.joinedNames(userId).queryKey,
    queryFn: ({ client, signal }) => readJoinedChannelNames(client, signal),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
}

/** Forgets the names read while the directory loaded: it has every channel
 * now, and a later stretch of loading reads them afresh. */
export function resetJoinedChannelNames(client: QueryClient): void {
  client.resetQueries({ queryKey: channelKeys.joinedNames._def });
}

function readJoinedChannelNames(
  client: QueryClient,
  signal: AbortSignal
): Promise<JoinedChannelName[]> {
  return Telemetry.span('search.channel_names.read', async (span) => {
    const read = await ResultAsync.fromPromise(
      walkCurrentJoinedChannels(client, getGraphqlSoupClient(), signal),
      (error) => error
    );
    if (read.isErr()) {
      // Ended by its readers (the directory loaded, the Search closed, a
      // login), not failed.
      if (signal.aborted) span.setAttr('search.channel_names.aborted', true);
      else span.error(read.error);
      throw read.error;
    }
    span.setAttr('search.channel_names.count', read.value.length);
    return read.value.map(({ id, name }) => ({ id, name }));
  });
}

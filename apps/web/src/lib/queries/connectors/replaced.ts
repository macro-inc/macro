import { throwOnErr } from '@core/util/result';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type { ReplacedApp } from '@service-cognition/generated/schemas';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { connectorKeys } from './keys';

export type { ReplacedApp } from '@service-cognition/generated/schemas';

const NONE: readonly ReplacedApp[] = [];

function replacedQueryOptions(enabled: boolean) {
  return queryOptions({
    queryKey: connectorKeys.replaced.queryKey,
    queryFn: async () =>
      await throwOnErr(
        async () => await cognitionApiServiceClient.listReplacedConnectors()
      ),
    enabled,
    staleTime: 60 * 1000,
  });
}

export type ReplacedConnectors = {
  /** The apps to reconnect, in name order; empty until loaded. */
  apps: Accessor<readonly ReplacedApp[]>;
  /** True until a read has answered (and while reads fail). */
  loading: Accessor<boolean>;
};

/**
 * The apps the viewer connected through the service Macro replaced when they
 * moved onto `connect-v2`, which they have not connected again: what the
 * reconnect notice lists. Read only while `enabled` (the viewer is on the
 * flag).
 */
export function useReplacedConnectors(
  enabled: Accessor<boolean>
): ReplacedConnectors {
  const query = useQuery(() => replacedQueryOptions(enabled()));
  return {
    apps: () => (enabled() && query.data ? query.data.apps : NONE),
    loading: () => !enabled() || query.data === undefined || query.isError,
  };
}

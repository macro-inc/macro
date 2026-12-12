import { integrationId } from '@core/connectors/integration-id';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type { PreviousApp } from '@service-cognition/generated/schemas';
import { useMutation, useQuery } from '@tanstack/solid-query';
import { connectorKeys } from './keys';

export type { PreviousApp } from '@service-cognition/generated/schemas';

/**
 * The server's previous apps, each integration once: an old product id
 * the server still names (`google_drive`) is its integration (`google`).
 */
export function previousAppsByIntegration(
  apps: readonly PreviousApp[]
): PreviousApp[] {
  const seen = new Map<string, PreviousApp>();
  for (const app of apps) {
    const slug = integrationId(app.slug);
    const kept = seen.get(slug);
    if (!kept) {
      seen.set(slug, { ...app, slug });
      continue;
    }
    // Connectable if any spelling of it is.
    if (app.connectable && !kept.connectable)
      seen.set(slug, { ...kept, connectable: true });
  }
  return [...seen.values()];
}

async function fetchPreviousApps(): Promise<PreviousApp[]> {
  return previousAppsByIntegration(
    await throwOnErr(
      async () => await cognitionApiServiceClient.listPreviousApps()
    )
  );
}

/**
 * The viewer's apps from a setup Macro no longer runs and not connected
 * again, by name. Refetches on mount and focus: connecting one in another
 * window takes it off.
 */
export function usePreviousApps(options?: {
  /** A surface that only points at the list: reuse a recent read. */
  background?: boolean;
}) {
  const background = options?.background ?? false;
  return useQuery(() => ({
    queryKey: connectorKeys.previous.queryKey,
    queryFn: fetchPreviousApps,
    staleTime: background ? 60 * 1000 : 0,
  }));
}

/** Stop listing the viewer's previous apps; nothing is revoked. */
export function useForgetPreviousAppsMutation() {
  return useMutation(() => ({
    mutationFn: async () =>
      await Telemetry.span('connector.forget_previous', async () => {
        await throwOnErr(
          async () => await cognitionApiServiceClient.forgetPreviousApps()
        );
      }),
    onSuccess: () => {
      queryClient.setQueryData<PreviousApp[]>(
        connectorKeys.previous.queryKey,
        []
      );
    },
    onSettled: () =>
      queryClient.invalidateQueries({
        queryKey: connectorKeys.previous.queryKey,
      }),
  }));
}

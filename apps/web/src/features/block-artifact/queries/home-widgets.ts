/**
 * The artifacts a person shows on their Home, as widgets, kept on the server
 * so they follow the person across devices. Only the person adds, changes or
 * removes their own: the routes refuse any page, agent or program. The server
 * lists only artifacts the person can still open.
 */

import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import type {
  ArtifactHomeWidget,
  ArtifactHomeWidgetSettings,
} from '@service-storage/artifacts';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

const KEY = artifactKeys.homeWidgets.queryKey;

function homeWidgetsQueryOptions() {
  return queryOptions({
    queryKey: KEY,
    queryFn: async (): Promise<ArtifactHomeWidget[]> =>
      (await throwOnErr(() => storageServiceClient.artifacts.homeWidgets()))
        .widgets,
    staleTime: 60_000,
    reconcile: 'documentId',
  });
}

/** The person's Home widgets; nothing is asked while `enabled` is false. */
export function useHomeWidgets(enabled: Accessor<boolean>) {
  return useQuery(
    () => ({ ...homeWidgetsQueryOptions(), enabled: enabled() }),
    () => queryClient
  );
}

/** What adding a widget sends. */
export type AddHomeWidgetArgs = {
  documentId: string;
  settings: ArtifactHomeWidgetSettings;
  /** The add interaction's trace, captured before the dialogs it awaited. */
  parent?: TraceContext;
};

/** Add an artifact to Home, with a toast saying what happened. */
export function useAddHomeWidget() {
  return useMutation(
    () => ({
      mutationFn: (args: AddHomeWidgetArgs) =>
        (args.parent ?? Telemetry.captureContext()).run(() =>
          throwOnErr(() =>
            storageServiceClient.artifacts.addHomeWidget(
              args.documentId,
              args.settings
            )
          )
        ),
      onSuccess: () => toast.success(t('artifacts.homeAdded')),
      onError: (error: unknown) => {
        toast.failure(
          thrownResultErrorHasCode(error, 'CONFLICT')
            ? t('artifacts.homeFull')
            : t('artifacts.homeAddFailed')
        );
      },
      onSettled: () => queryClient.invalidateQueries({ queryKey: KEY }),
    }),
    () => queryClient
  );
}

type Snapshot = { previous: ArtifactHomeWidget[] | undefined };

async function snapshotWidgets(): Promise<Snapshot> {
  await queryClient.cancelQueries({ queryKey: KEY });
  return { previous: queryClient.getQueryData<ArtifactHomeWidget[]>(KEY) };
}

function restoreWidgets(context: Snapshot | undefined) {
  if (context?.previous) queryClient.setQueryData(KEY, context.previous);
}

/** Remove an artifact from Home; the widget leaves at once. */
export function useRemoveHomeWidget() {
  return useMutation(
    () => ({
      mutationFn: (documentId: string) =>
        throwOnErr(() =>
          storageServiceClient.artifacts.removeHomeWidget(documentId)
        ),
      onMutate: async (documentId: string) => {
        const context = await snapshotWidgets();
        queryClient.setQueryData<ArtifactHomeWidget[]>(KEY, (widgets) =>
          widgets?.filter((widget) => widget.documentId !== documentId)
        );
        return context;
      },
      onSuccess: () => toast.success(t('artifacts.homeRemoved')),
      onError: (_error: unknown, _documentId: string, context?: Snapshot) => {
        restoreWidgets(context);
        toast.failure(t('artifacts.homeRemoveFailed'));
      },
      onSettled: () => queryClient.invalidateQueries({ queryKey: KEY }),
    }),
    () => queryClient
  );
}

/** Put the person's widgets in a new order; Home shows it at once. */
export function useReorderHomeWidgets() {
  return useMutation(
    () => ({
      mutationFn: (order: string[]) =>
        throwOnErr(() =>
          storageServiceClient.artifacts.reorderHomeWidgets(order)
        ),
      onMutate: async (order: string[]) => {
        const context = await snapshotWidgets();
        queryClient.setQueryData<ArtifactHomeWidget[]>(KEY, (widgets) =>
          widgets
            ? [...widgets].sort(
                (a, b) =>
                  order.indexOf(a.documentId) - order.indexOf(b.documentId)
              )
            : widgets
        );
        return context;
      },
      onError: (_error: unknown, _order: string[], context?: Snapshot) =>
        restoreWidgets(context),
      onSettled: () => queryClient.invalidateQueries({ queryKey: KEY }),
    }),
    () => queryClient
  );
}

/**
 * Save the height a widget's page measured, so Home reserves its slot next
 * time. Quiet: a widget removed meanwhile answers 404, which is fine, since
 * the server never adds one back for a late save.
 */
export async function saveHomeWidgetHeight(
  widget: ArtifactHomeWidget,
  height: number
) {
  const settings: ArtifactHomeWidgetSettings = { ...widget.settings, height };
  const saved = await storageServiceClient.artifacts.updateHomeWidget(
    widget.documentId,
    settings
  );
  if (saved.isErr()) return;

  queryClient.setQueryData<ArtifactHomeWidget[]>(KEY, (widgets) =>
    widgets?.map((stored) =>
      stored.documentId === widget.documentId
        ? { ...stored, settings: { ...stored.settings, height } }
        : stored
    )
  );
}

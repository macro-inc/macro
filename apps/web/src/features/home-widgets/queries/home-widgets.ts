/**
 * The items a person shows on their Home, as widgets, kept on the server so
 * they follow the person across devices. Only the person adds, changes or
 * removes their own: the routes refuse any page, agent or program. The
 * server lists only items the person can still open.
 */

import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type {
  HomeWidget,
  HomeWidgetItemType,
  HomeWidgetSettings,
} from '@service-storage/home-widgets';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { homeWidgetKeys } from './keys';

const KEY = homeWidgetKeys.list.queryKey;

function homeWidgetsQueryOptions() {
  return queryOptions({
    queryKey: KEY,
    queryFn: async (): Promise<HomeWidget[]> =>
      (await throwOnErr(() => storageServiceClient.homeWidgets.list())).widgets,
    staleTime: 60_000,
    reconcile: 'itemId',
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
  itemType: HomeWidgetItemType;
  itemId: string;
  settings: HomeWidgetSettings;
  /** The add interaction's trace, captured before the dialogs it awaited. */
  parent?: TraceContext;
};

/** Add an item to Home, with a toast saying what happened. */
export function useAddHomeWidget() {
  return useMutation(
    () => ({
      mutationFn: (args: AddHomeWidgetArgs) =>
        (args.parent ?? Telemetry.captureContext()).run(() =>
          throwOnErr(() =>
            storageServiceClient.homeWidgets.add({
              entityType: args.itemType,
              entityId: args.itemId,
              settings: args.settings,
            })
          )
        ),
      onSuccess: () => toast.success(t('homeWidgets.added')),
      onError: (error: unknown) => {
        toast.failure(
          thrownResultErrorHasCode(error, 'CONFLICT')
            ? t('homeWidgets.full')
            : t('homeWidgets.addFailed')
        );
      },
      onSettled: () => queryClient.invalidateQueries({ queryKey: KEY }),
    }),
    () => queryClient
  );
}

type Snapshot = { previous: HomeWidget[] | undefined };

async function snapshotWidgets(): Promise<Snapshot> {
  await queryClient.cancelQueries({ queryKey: KEY });
  return { previous: queryClient.getQueryData<HomeWidget[]>(KEY) };
}

function restoreWidgets(context: Snapshot | undefined) {
  if (context?.previous) queryClient.setQueryData(KEY, context.previous);
}

/** Remove an item from Home; the widget leaves at once. */
export function useRemoveHomeWidget() {
  return useMutation(
    () => ({
      mutationFn: (itemId: string) =>
        throwOnErr(() => storageServiceClient.homeWidgets.remove(itemId)),
      onMutate: async (itemId: string) => {
        const context = await snapshotWidgets();
        queryClient.setQueryData<HomeWidget[]>(KEY, (widgets) =>
          widgets?.filter((widget) => widget.itemId !== itemId)
        );
        return context;
      },
      onSuccess: () => toast.success(t('homeWidgets.removed')),
      onError: (_error: unknown, _itemId: string, context?: Snapshot) => {
        restoreWidgets(context);
        toast.failure(t('homeWidgets.removeFailed'));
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
        throwOnErr(() => storageServiceClient.homeWidgets.reorder(order)),
      onMutate: async (order: string[]) => {
        const context = await snapshotWidgets();
        queryClient.setQueryData<HomeWidget[]>(KEY, (widgets) =>
          widgets
            ? [...widgets].sort(
                (a, b) => order.indexOf(a.itemId) - order.indexOf(b.itemId)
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
 * Save the height a widget measured, so Home reserves its slot next time.
 * Quiet: a widget removed meanwhile answers 404, which is fine, since the
 * server never adds one back for a late save.
 */
export async function saveHomeWidgetHeight(widget: HomeWidget, height: number) {
  const settings: HomeWidgetSettings = { ...widget.settings, height };
  const saved = await storageServiceClient.homeWidgets.update(
    widget.itemId,
    settings
  );
  if (saved.isErr()) return;

  queryClient.setQueryData<HomeWidget[]>(KEY, (widgets) =>
    widgets?.map((stored) =>
      stored.itemId === widget.itemId
        ? { ...stored, settings: { ...stored.settings, height } }
        : stored
    )
  );
}

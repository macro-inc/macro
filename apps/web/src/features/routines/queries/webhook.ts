import {
  startUiOperation,
  type UiOperation,
} from '@app/observability/ui-operation';
import { throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type {
  MintedWebhookResponse,
  WebhookInfo,
} from '@service-scheduled-action/generated/schemas';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { RoutineWebhookState } from '../core/webhook';
import { scheduledActionKeys } from './keys';

type Minted = MintedWebhookResponse & { scheduleId: string };

/**
 * A URL change and the UI operation of the click that asked for it, started
 * before the mutation's awaits: the request's span is its child, and the
 * operation finishes when the mutation settles, as failed when it failed.
 */
type WebhookChange = { scheduleId: string; operation: UiOperation };

function clicked(name: string, scheduleId: string): UiOperation {
  return startUiOperation(name, { attributes: { 'routine.id': scheduleId } });
}

/** A change that succeeded is done once the panel has painted its answer. */
function operationSucceeded(_result: unknown, { operation }: WebhookChange) {
  operation.afterPaint();
}

/** Any rejection fails the change, whatever it was rejected with. */
function operationFailed(_error: unknown, { operation }: WebhookChange) {
  operation.span.error('routine webhook change failed');
  operation.finish('error');
}

/**
 * `request`, with `span` marked failed when it throws: an error answer, which
 * `throwOnErr` throws, or a request that never got one (a token refresh that
 * rejected).
 */
async function failingSpan<T>(
  span: Span,
  request: () => Promise<T>
): Promise<T> {
  try {
    return await request();
  } catch (error) {
    span.error(error);
    throw error;
  }
}

/** The routine's URL without its secret; `null` when it has none. */
async function fetchWebhook(scheduleId: string): Promise<WebhookInfo | null> {
  const status = await throwOnErr(() =>
    scheduledActionClient.getWebhook(scheduleId)
  );
  return status.webhook ?? null;
}

export function routineWebhookQueryOptions(
  scheduleId: string | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: scheduledActionKeys.webhook({
      scheduleId: scheduleId ?? '__none__',
    }).queryKey,
    enabled: enabled && Boolean(scheduleId),
    queryFn: () => fetchWebhook(scheduleId!),
  });
}

/** A read still in flight began before this write, so it is cancelled first. */
async function setWebhook(scheduleId: string, webhook: WebhookInfo | null) {
  const { queryKey } = scheduledActionKeys.webhook({ scheduleId });
  await queryClient.cancelQueries({ queryKey });
  queryClient.setQueryData(queryKey, webhook);
}

async function mintWebhook({
  scheduleId,
  operation,
}: WebhookChange): Promise<Minted> {
  return operation.run(() =>
    Telemetry.span('routine.webhook.create', async (span) => {
      span.setAttr('routine.id', scheduleId);
      const minted = await failingSpan(span, () =>
        throwOnErr(() => scheduledActionClient.mintWebhook(scheduleId))
      );
      span.setAttr('routine.webhook.hook_id', minted.hookId);
      await setWebhook(scheduleId, {
        hookId: minted.hookId,
        createdAt: minted.createdAt,
      });
      return { ...minted, scheduleId };
    })
  );
}

async function removeWebhook({ scheduleId, operation }: WebhookChange) {
  return operation.run(() =>
    Telemetry.span('routine.webhook.delete', async (span) => {
      span.setAttr('routine.id', scheduleId);
      await failingSpan(span, () =>
        throwOnErr(() => scheduledActionClient.removeWebhook(scheduleId))
      );
      await setWebhook(scheduleId, null);
    })
  );
}

/**
 * A saved routine's webhook URL and how to make, replace or delete it. Its
 * secret is known only in the response that made it; afterwards the panel
 * shows when it was made and last used. It loads while a panel showing it is
 * mounted.
 */
export function createRoutineWebhook(
  scheduleId: Accessor<string | undefined>
): Accessor<RoutineWebhookState> {
  const [panels, setPanels] = createSignal(0);
  const query = useQuery(() =>
    routineWebhookQueryOptions(scheduleId(), panels() > 0)
  );
  // The secret lives only here, while a panel shows it: closing the last
  // panel forgets it, a mint answered after that is dropped (`closed` counts
  // the times the last panel closed), and the mutation keeps no copy
  // (`gcTime: 0`, reset).
  const [minted, setMinted] = createSignal<Minted>();
  let closed = 0;
  // The mutation's own `onSuccess` and `onError` run even when the panel
  // unmounts first, unlike callbacks passed to `mutate`, so the operation
  // always finishes.
  // Offline, a change fails at once instead of pausing: a paused mutation
  // would hold the click's operation open until it timed out.
  const create = useMutation(() => ({
    mutationFn: mintWebhook,
    onSuccess: operationSucceeded,
    onError: operationFailed,
    networkMode: 'always',
    gcTime: 0,
  }));
  const remove = useMutation(() => ({
    mutationFn: removeWebhook,
    onSuccess: operationSucceeded,
    onError: operationFailed,
    networkMode: 'always',
  }));
  return () => {
    const id = scheduleId();
    const fresh = minted();
    return {
      webhook: queryReadyGate(query) ? query.data : undefined,
      created:
        fresh && fresh.scheduleId === id
          ? { url: fresh.url, secret: fresh.secret }
          : undefined,
      failed: query.isError || create.isError || remove.isError,
      pending: create.isPending || remove.isPending,
      load: () => {
        setPanels((count) => count + 1);
        onCleanup(() => {
          if (setPanels((count) => count - 1) > 0) return;
          closed += 1;
          setMinted(undefined);
        });
      },
      create: () => {
        if (!id) return;
        const asked = closed;
        create.mutate(
          {
            scheduleId: id,
            operation: clicked('routine.webhook.create_url', id),
          },
          {
            onSuccess: (fresh) => {
              if (asked === closed) setMinted(fresh);
              create.reset();
            },
          }
        );
      },
      remove: () => {
        if (!id) return;
        remove.mutate(
          {
            scheduleId: id,
            operation: clicked('routine.webhook.delete_url', id),
          },
          { onSuccess: () => setMinted(undefined) }
        );
      },
    };
  };
}

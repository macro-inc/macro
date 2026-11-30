import { beginInteraction, type Interaction } from '@app/observability/flow';
import {
  type ResultError,
  ThrownResultError,
  throwOnErr,
} from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type {
  MintedWebhookResponse,
  WebhookInfo,
} from '@service-scheduled-action/generated/schemas';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { RoutineWebhookState } from '../core/webhook';
import { scheduledActionKeys } from './keys';

type Minted = MintedWebhookResponse & { scheduleId: string };

/**
 * A URL change and the interaction of the click that asked for it, begun
 * before the mutation's awaits: the request's span is its child, and the
 * interaction ends when the mutation settles, marked failed when it failed.
 */
type WebhookChange = { scheduleId: string; interaction: Interaction };

function clicked(name: string, scheduleId: string): Interaction {
  return beginInteraction(name, { attributes: { 'routine.id': scheduleId } });
}

function endInteraction(
  _result: unknown,
  error: unknown,
  { interaction }: WebhookChange
) {
  if (error) interaction.span.error('routine webhook change failed');
  interaction.end();
}

/** `request`'s answer, with `span` marked failed when it is an error. */
async function failingSpan<T, E extends string>(
  span: Span,
  request: PromiseLike<Result<T, ResultError<E>[]>>
): Promise<Result<T, ResultError<E>[]>> {
  const answer = await request;
  if (answer.isErr()) span.error(new ThrownResultError(answer.error));
  return answer;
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
  interaction,
}: WebhookChange): Promise<Minted> {
  return interaction.span.run(() =>
    Telemetry.span('routine.webhook.create', async (span) => {
      span.setAttr('routine.id', scheduleId);
      const minted = await throwOnErr(() =>
        failingSpan(span, scheduledActionClient.mintWebhook(scheduleId))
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

async function removeWebhook({ scheduleId, interaction }: WebhookChange) {
  return interaction.span.run(() =>
    Telemetry.span('routine.webhook.delete', async (span) => {
      span.setAttr('routine.id', scheduleId);
      await throwOnErr(() =>
        failingSpan(span, scheduledActionClient.removeWebhook(scheduleId))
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
  // The mutation's own `onSettled` runs even when the panel unmounts first,
  // unlike a callback passed to `mutate`, so the interaction always ends.
  // Offline, a change fails at once instead of pausing: a paused mutation
  // would hold the click's interaction open until the network came back, or
  // forever if the mutation cache were cleared meanwhile.
  const create = useMutation(() => ({
    mutationFn: mintWebhook,
    onSettled: endInteraction,
    networkMode: 'always',
    gcTime: 0,
  }));
  const remove = useMutation(() => ({
    mutationFn: removeWebhook,
    onSettled: endInteraction,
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
            interaction: clicked('routine.webhook.create_url', id),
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
            interaction: clicked('routine.webhook.delete_url', id),
          },
          { onSuccess: () => setMinted(undefined) }
        );
      },
    };
  };
}

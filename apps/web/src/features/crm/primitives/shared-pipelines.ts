import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  untrack,
} from 'solid-js';
import type { LastPipeline, PipelinesSource } from '../context/pipelines';
import { landingPipeline } from '../core/navigation';

type SharedPipelineNavigation = {
  /** CRM access is denied: only pipelines shared with the viewer open. */
  denied: Accessor<boolean>;
  /** Customers shows Companies, its default tab, with nothing open over it. */
  onDefaultTab: Accessor<boolean>;
  /** The pipeline the route names. */
  pipelineId: Accessor<string | undefined>;
  source: Pick<
    PipelinesSource,
    'pipelines' | 'loading' | 'error' | 'readAt' | 'refresh'
  >;
  lastOpened: LastPipeline;
  /** Shows a pipeline in place of the current location. */
  land(pipelineId: string): void;
};

/**
 * Access as Customers has seen it. `revoked` is a denial that arrived with
 * Customers open, and `staleRead` the read time of the list it held then.
 */
type Access =
  | { kind: 'allowed' }
  | { kind: 'denied' }
  | { kind: 'revoked'; staleRead: number | undefined };

const ALLOWED: Access = { kind: 'allowed' };
const DENIED: Access = { kind: 'denied' };

/**
 * Keeps Customers usable for a member without CRM access: its default tab
 * opens one of their pipelines instead of the access-denied screen, and a
 * pipeline the cached list lacks is read again once, since nothing tells this
 * client that a pipeline was shared with the viewer.
 *
 * A list read before access turned denied still holds the team's pipelines.
 * Only a later read counts, by its read time rather than by a refresh
 * settling: the access change cancels queries and restores their old data,
 * and a failed read keeps it too.
 */
export function createSharedPipelineNavigation(
  input: SharedPipelineNavigation
) {
  const access = createMemo<Access>((before) => {
    if (!input.denied()) return ALLOWED;
    if (before === undefined) return DENIED;
    if (before.kind !== 'allowed') return before;
    return { kind: 'revoked', staleRead: untrack(input.source.readAt) };
  });
  createEffect(
    on(access, (current) => {
      if (current.kind === 'revoked')
        fireAndForget(input.source.refresh(), 'crm.pipelines');
    })
  );
  const listCurrent = () => {
    const current = access();
    if (current.kind !== 'revoked') return true;
    const readAt = input.source.readAt();
    return readAt !== undefined && readAt !== current.staleRead;
  };
  const rereading = () => !listCurrent() && !input.source.error();

  const shown = () =>
    input.source
      .pipelines()
      .find((pipeline) => pipeline.id === input.pipelineId());
  createEffect(
    on(
      () =>
        input.lastOpened.known() && listCurrent() ? shown()?.id : undefined,
      (id) => {
        if (id) input.lastOpened.remember(id);
      }
    )
  );

  const [lookingUp, setLookingUp] = createSignal<string>();
  /** The route's pipeline last read again, and the list's read time then. */
  const [lookedUp, setLookedUp] = createSignal<{
    id: string;
    readAt: number | undefined;
  }>();
  const unopenable = () => {
    const id = input.lastOpened.id();
    if (
      !id ||
      !input.denied() ||
      !listCurrent() ||
      input.source.readAt() === undefined ||
      input.source.error() ||
      input.source.pipelines().some((pipeline) => pipeline.id === id)
    )
      return;
    // The route's own pipeline counts as gone only once a list read after its
    // lookup started lacks it: a cancelled lookup restores the old list.
    const lookup = lookedUp();
    if (
      id === input.pipelineId() &&
      (lookup?.id !== id ||
        lookingUp() === id ||
        input.source.readAt() === lookup.readAt)
    )
      return;
    return id;
  };
  createEffect(
    on(unopenable, (id) => {
      if (id) input.lastOpened.forget();
    })
  );

  const landsOnPipeline = () => input.denied() && input.onDefaultTab();
  const landing = () =>
    landsOnPipeline() && input.lastOpened.known() && listCurrent()
      ? landingPipeline(input.source.pipelines(), input.lastOpened.id())
      : undefined;
  createEffect(
    on(
      () => landing()?.id,
      (id) => {
        if (id) input.land(id);
      }
    )
  );

  async function lookUp(id: string) {
    setLookingUp(id);
    try {
      await input.source.refresh();
    } finally {
      setLookingUp(undefined);
    }
  }
  const missing = () => {
    const id = input.pipelineId();
    if (!id || input.source.loading() || shown()) return;
    return id;
  };
  createEffect(
    on(missing, (id) => {
      if (!id || id === lookedUp()?.id) return;
      setLookedUp({ id, readAt: input.source.readAt() });
      fireAndForget(lookUp(id), 'crm.pipelines');
    })
  );

  return {
    /** Customers is about to show a pipeline in place of the access-denied screen. */
    landing: () =>
      landsOnPipeline() &&
      (input.source.loading() ||
        !input.lastOpened.known() ||
        rereading() ||
        landing() !== undefined),
    /** The route's pipeline is missing from the list, which is being read again. */
    lookingUp: () => {
      const id = lookingUp();
      return id !== undefined && id === input.pipelineId();
    },
  };
}

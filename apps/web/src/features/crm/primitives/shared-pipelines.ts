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
  source: Pick<PipelinesSource, 'pipelines' | 'loading' | 'error' | 'refresh'>;
  lastOpened: LastPipeline;
  /** Shows a pipeline in place of the current location. */
  land(pipelineId: string): void;
};

type Denial = {
  denied: boolean;
  /** Re-reads asked for so far, one per change into denied. */
  read: number;
  /** The list predates this denial until re-read `read` settles. */
  stale: boolean;
};

/**
 * Keeps Customers usable for a member without CRM access: its default tab
 * opens one of their pipelines instead of the access-denied screen, and a
 * pipeline the cached list lacks is read again once, since nothing tells this
 * client that a pipeline was shared with the viewer.
 *
 * A list loaded before access turned denied still holds the team's pipelines,
 * so it is read again and nothing lands or is remembered until that read
 * settles.
 */
export function createSharedPipelineNavigation(
  input: SharedPipelineNavigation
) {
  const [lookingUp, setLookingUp] = createSignal<string>();
  // A memo, so every effect below sees a denial before it can land on the
  // list loaded while access was allowed.
  const denial = createMemo<Denial>((before) => {
    const denied = input.denied();
    const read = before?.read ?? 0;
    if (!denied)
      return before && !before.denied ? before : { denied, read, stale: false };
    if (before?.denied) return before;
    return before && !untrack(input.source.loading)
      ? { denied, read: read + 1, stale: true }
      : { denied, read, stale: false };
  });
  const [settled, setSettled] = createSignal(0);
  async function reread(read: number) {
    try {
      await input.source.refresh();
    } finally {
      setSettled((before) => Math.max(before, read));
    }
  }
  createEffect(
    on(
      () => (denial().stale ? denial().read : undefined),
      (read) => {
        if (read !== undefined) fireAndForget(reread(read), 'crm.pipelines');
      }
    )
  );
  const listCurrent = () => !denial().stale || settled() >= denial().read;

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
  const unopenable = () => {
    const id = input.lastOpened.id();
    if (
      !id ||
      !input.denied() ||
      !listCurrent() ||
      input.source.loading() ||
      input.source.error() ||
      lookingUp() === id
    )
      return;
    return input.source.pipelines().some((pipeline) => pipeline.id === id)
      ? undefined
      : id;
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

  let lookedUp: string | undefined;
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
      if (!id || id === lookedUp) return;
      lookedUp = id;
      fireAndForget(lookUp(id), 'crm.pipelines');
    })
  );

  return {
    /** Customers is about to show a pipeline in place of the access-denied screen. */
    landing: () =>
      landsOnPipeline() &&
      (input.source.loading() ||
        !input.lastOpened.known() ||
        !listCurrent() ||
        landing() !== undefined),
    /** The route's pipeline is missing from the list, which is being read again. */
    lookingUp: () => {
      const id = lookingUp();
      return id !== undefined && id === input.pipelineId();
    },
  };
}

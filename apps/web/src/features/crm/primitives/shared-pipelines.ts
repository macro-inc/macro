import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';
import type { LastPipeline, PipelinesSource } from '../context/pipelines';
import { landingPipeline } from '../core/navigation';

type SharedPipelineNavigation = {
  /** CRM access is denied: only pipelines shared with the viewer open. */
  denied: Accessor<boolean>;
  /** Customers shows Companies, its default tab, with nothing open over it. */
  onDefaultTab: Accessor<boolean>;
  /** The pipeline the route names. */
  pipelineId: Accessor<string | undefined>;
  source: Pick<PipelinesSource, 'pipelines' | 'loading' | 'refresh'>;
  lastOpened: LastPipeline;
  /** Shows a pipeline in place of the current location. */
  land(pipelineId: string): void;
};

/**
 * Keeps Customers usable for a member without CRM access: its default tab
 * opens one of their pipelines instead of the access-denied screen, and a
 * pipeline the cached list lacks is read again once, since nothing tells this
 * client that a pipeline was shared with the viewer.
 */
export function createSharedPipelineNavigation(
  input: SharedPipelineNavigation
) {
  const shown = () =>
    input.source
      .pipelines()
      .find((pipeline) => pipeline.id === input.pipelineId());
  createEffect(
    on(
      () => (input.lastOpened.known() ? shown()?.id : undefined),
      (id) => {
        if (id) input.lastOpened.remember(id);
      }
    )
  );

  const landsOnPipeline = () => input.denied() && input.onDefaultTab();
  const landing = () =>
    landsOnPipeline() && input.lastOpened.known()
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

  const [lookingUp, setLookingUp] = createSignal<string>();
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
        landing() !== undefined),
    /** The route's pipeline is missing from the list, which is being read again. */
    lookingUp: () => {
      const id = lookingUp();
      return id !== undefined && id === input.pipelineId();
    },
  };
}

import { type Accessor, createEffect, createSignal } from 'solid-js';
import type { CombinedEntity } from './entityUtils';

/** Tracks explicit pointer or keyboard intent, separate from the default selected row. */
export function createEntityHighlightIntent(options: {
  entities: Accessor<CombinedEntity[]>;
  onHighlightedEntity: () =>
    | ((entity: CombinedEntity | undefined) => void)
    | undefined;
}) {
  const [intentEntityId, setIntentEntityId] = createSignal<string>();
  let pointerIntentEntityId: string | undefined;

  createEffect(() => {
    const report = options.onHighlightedEntity();
    if (!report) return;
    const id = intentEntityId();
    report(options.entities().find((entity) => entity.id === id));
  });

  const clear = () => {
    pointerIntentEntityId = undefined;
    setIntentEntityId(undefined);
  };

  return {
    clear,
    pointer: (id: string) => {
      pointerIntentEntityId = id;
      setIntentEntityId(id);
    },
    keyboard: (id: string | undefined) => {
      pointerIntentEntityId = undefined;
      setIntentEntityId(id);
    },
    pointerLeave: (id: string | undefined) => {
      if (pointerIntentEntityId !== id) return;
      clear();
    },
  };
}

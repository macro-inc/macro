import { useArtifact } from '@app/features/block-artifact/queries/artifact';
import {
  refreshRoutineIds,
  useRefreshes,
} from '@app/features/block-artifact/queries/refresh';
import { useRoutineQuery } from '@app/features/routines/queries/routines';
import { createSteadyFlag } from '@core/util/steady-flag';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import type { RoutineTask } from '@service-scheduled-action/generated/schemas';
import { type Accessor, createMemo, mapArray } from 'solid-js';
import {
  type ArtifactBacking,
  type Resolved,
  visibleCards,
} from '../core/artifact-backing';
import type { CardItem } from '../core/types';

const PENDING = { kind: 'pending' } as const;
const known = <T>(value: T): Resolved<T> => ({ kind: 'known', value });

/**
 * How long database and routine cards wait for the facts that could hide
 * them. A preview that fails, or a query paused offline, never settles; past
 * this, what is still unknown stands for nothing and those cards show.
 */
const MAX_HOLD_MS = 3000;

/**
 * What one document card stands for: nothing unless it is an artifact, else
 * its own database and the routines its page may run. A failed read counts
 * as nothing, so the cards it would hide still show.
 */
function createDocumentBacking(
  id: string
): Accessor<Resolved<ArtifactBacking | undefined>> {
  const [preview] = useItemPreview(() => ({ id, type: 'document' }));
  const isArtifact = () => {
    const item = preview();
    return (
      isAccessiblePreviewItem(item) &&
      item.type === 'document' &&
      item.fileType?.toLowerCase() === 'artifact'
    );
  };
  const artifact = useArtifact(() => id, isArtifact);
  const refreshes = useRefreshes(() => id, isArtifact);
  return () => {
    if (preview().loading) return PENDING;
    if (!isArtifact()) return known(undefined);
    if (artifact.isPending || refreshes.isPending) return PENDING;
    return known({
      documentId: id,
      databaseId: artifact.isSuccess
        ? (artifact.data.databaseId ?? undefined)
        : undefined,
      routineIds: refreshes.isSuccess ? refreshRoutineIds(refreshes.data) : [],
    });
  };
}

/** A routine card's task, which says what the routine reads and writes. */
function createRoutineTask(
  id: string
): Accessor<Resolved<RoutineTask | undefined>> {
  const routine = useRoutineQuery(() => id);
  return () => {
    if (routine.isPending) return PENDING;
    return known(routine.isSuccess ? routine.data.task : undefined);
  };
}

/**
 * The cards a widget draws: an artifact stands for its own database and the
 * routines that feed or refresh it, so their cards are left out when the
 * artifact's card is there. See {@link visibleCards}. Past `MAX_HOLD_MS`
 * what is still loading counts as standing for nothing.
 */
export function createVisibleCards(
  items: Accessor<readonly CardItem[]>
): Accessor<CardItem[]> {
  const waitedLongEnough = createSteadyFlag(() => true, MAX_HOLD_MS);
  const settle = <T>(resolved: Resolved<T | undefined>) =>
    resolved.kind === 'pending' && waitedLongEnough()
      ? known<T | undefined>(undefined)
      : resolved;
  const documents = mapArray(
    () => items().filter((item) => item.type === 'document'),
    (item) => [item.id, createDocumentBacking(item.id)] as const
  );
  const routines = mapArray(
    () => items().filter((item) => item.type === 'routine'),
    (item) => [item.id, createRoutineTask(item.id)] as const
  );
  return createMemo(() =>
    visibleCards(
      items(),
      new Map(documents().map(([id, resolved]) => [id, settle(resolved())])),
      new Map(routines().map(([id, resolved]) => [id, settle(resolved())]))
    )
  );
}

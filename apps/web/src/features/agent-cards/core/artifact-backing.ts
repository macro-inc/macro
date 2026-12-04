import type { RoutineTask } from '@service-scheduled-action/generated/schemas';
import { match } from 'ts-pattern';
import type { CardItem } from './types';

/**
 * What an artifact a cards widget shows stands for: its own database and
 * the routines its page may run (its refreshes). A card for either is the
 * artifact's, as a form's database is the form's.
 */
export type ArtifactBacking = {
  documentId: string;
  databaseId?: string;
  routineIds: readonly string[];
};

/**
 * Where one card's facts stand: still loading, or known. A document that is
 * not an artifact, or one the viewer can't read, is known and backs nothing.
 */
export type Resolved<T> = { kind: 'pending' } | { kind: 'known'; value: T };

/**
 * Whether a routine serves one of the given items (an artifact or its
 * database): an entity knob holds one, or its code or instructions name one.
 * A routine that writes an artifact's rows names the artifact or its
 * database somewhere, so this finds the feeding routine an agent wrote.
 */
export function routineServes(
  task: RoutineTask,
  ids: readonly string[]
): boolean {
  if (ids.length === 0) return false;
  const names = (text: string | undefined) =>
    !!text && ids.some((id) => text.includes(id));
  if (!('steps' in task)) {
    return names(task.prompt) || names(task.user_prompt);
  }
  return task.steps.some((step) =>
    match(step)
      .with({ type: 'agent' }, (agent) => names(agent.instructions))
      .with(
        { type: 'code' },
        (code) =>
          names(code.source) ||
          (code.knobs ?? []).some(
            (knob) =>
              knob.type === 'entity' &&
              !!knob.value &&
              ids.includes(knob.value.id)
          )
      )
      .exhaustive(() => false)
  );
}

/**
 * The cards to draw: every card, less the database and routine cards that
 * an artifact in the same widget stands for. Until every document card's
 * facts are known, database and routine cards wait, so a card never shows
 * and then disappears; so does a routine card while its routine loads, when
 * an artifact in the widget could own it.
 */
export function visibleCards(
  items: readonly CardItem[],
  documents: ReadonlyMap<string, Resolved<ArtifactBacking | undefined>>,
  routines: ReadonlyMap<string, Resolved<RoutineTask | undefined>>
): CardItem[] {
  const backings: ArtifactBacking[] = [];
  let documentsPending = false;
  for (const item of items) {
    if (item.type !== 'document') continue;
    const resolved = documents.get(item.id);
    if (!resolved || resolved.kind === 'pending') {
      documentsPending = true;
      continue;
    }
    if (resolved.value) backings.push(resolved.value);
  }
  const ownedDatabases = new Set(
    backings.flatMap((backing) =>
      backing.databaseId ? [backing.databaseId] : []
    )
  );
  const refreshRoutines = new Set(
    backings.flatMap((backing) => backing.routineIds)
  );
  const servedIds = backings.flatMap((backing) =>
    backing.databaseId
      ? [backing.documentId, backing.databaseId]
      : [backing.documentId]
  );

  return items.filter((item) => {
    if (item.type !== 'database' && item.type !== 'routine') return true;
    if (documentsPending) return false;
    if (item.type === 'database') return !ownedDatabases.has(item.id);
    if (refreshRoutines.has(item.id)) return false;
    if (servedIds.length === 0) return true;
    const routine = routines.get(item.id);
    if (!routine || routine.kind === 'pending') return false;
    return !(routine.value && routineServes(routine.value, servedIds));
  });
}

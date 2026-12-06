import { useUserId } from '@core/context/user';
import { lazyNamed } from '@core/util/lazyNamed';
import { openDialog } from '@ui/components/ImperativeDialog';
import { ok } from 'neverthrow';
import type {
  SubRoutineIconPicker,
  SubRoutineIconRequest,
} from './context/routine-slots';

const AppearanceEditor = lazyNamed(
  () => import('../entity-appearance/views/appearance-editor'),
  'AppearanceEditor'
);

/**
 * Opens the shared icon picker for a sub-routine the routine defines. A pick
 * changes the definition in the draft, which saves with the routine; nothing
 * is written on its own.
 */
export function useChangeSubRoutineIcon(): (
  request: SubRoutineIconRequest
) => SubRoutineIconPicker {
  const userId = useUserId();
  return (request) => {
    const actor = userId();
    if (!actor) return { close: () => {} };
    const rect = request.anchor?.getBoundingClientRect();
    return openDialog(AppearanceEditor, {
      entity: {
        type: 'routine',
        id: `sub-routine:${request.name}`,
        name: request.name,
        ownerId: actor,
        appearance: request.appearance,
        status: { kind: 'unscheduled' },
      },
      userId: actor,
      anchor: rect
        ? { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
        : undefined,
      isCurrent: () => userId() === actor,
      save: (appearance) => {
        request.onChange(appearance);
        return Promise.resolve(ok(undefined));
      },
    });
  };
}

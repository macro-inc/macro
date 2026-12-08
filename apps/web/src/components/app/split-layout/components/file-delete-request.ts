import type { EntityData } from '@entity';

export function fileDeleteRequest(
  entity: EntityData,
  onDelete: ((id: string) => void) | undefined,
  returnToList: () => void,
  onError: () => void
) {
  const id = entity.id;
  return {
    view: 'delete' as const,
    entities: [entity],
    onFinish: () => (onDelete ? onDelete(id) : returnToList()),
    onError,
  };
}

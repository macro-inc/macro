import { type EntityData, getEntityProjectId } from '@entity';
import { type Accessor, createMemo, createSignal } from 'solid-js';

type FolderMove = { id: string; from: string | false; to: string | false };

/**
 * The last move a file menu made, for a menu whose entity isn't reloaded after
 * one (an open file's metadata): while the entity still shows the folder moved
 * from, the move says where the item is now. Once the entity shows any other
 * folder, the move is done with, so a later move back made elsewhere doesn't
 * bring it back.
 */
export function createLastFolderMove(entity: Accessor<EntityData | undefined>) {
  const [last, setLast] = createSignal<FolderMove>();
  // Watched eagerly, so a folder the entity shows only briefly still counts.
  const settled = new WeakSet<FolderMove>();
  const unshown = createMemo(() => {
    const move = last();
    const current = entity();
    if (!move || settled.has(move) || current?.id !== move.id) return undefined;
    if (getEntityProjectId(current) === move.from) return move;
    settled.add(move);
    return undefined;
  });
  return {
    /** Records that `moved` went to the folder `to` (false: My Drive). */
    record: (moved: EntityData, to: string | false) =>
      setLast({ id: moved.id, from: getEntityProjectId(moved), to }),
    /** The entity with the folder this menu last moved it to, until it shows. */
    apply: (target: EntityData): EntityData => {
      const move = unshown();
      // An entity with no folder field (Quick Access's) can't show a move;
      // the picker treats its folder as unknown instead.
      if (move?.id !== target.id || !('projectId' in target)) return target;
      return { ...target, projectId: move.to || undefined };
    },
  };
}

import { type EntityData, getEntityProjectId } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createLastFolderMove } from './last-folder-move';

const file = (projectId?: string): EntityData => ({
  id: 'file',
  type: 'document',
  name: 'Plan',
  ownerId: 'macro|me',
  projectId,
});

describe('createLastFolderMove', () => {
  it('says where the file went until its data shows a move, then never again', () => {
    createRoot((dispose) => {
      const [entity, setEntity] = createSignal(file('a'));
      const lastMove = createLastFolderMove(entity);
      const folder = () => getEntityProjectId(lastMove.apply(entity()));

      expect(folder()).toBe('a');
      lastMove.record(entity(), 'b');
      expect(folder()).toBe('b');

      // The data catches up, then the file is moved back from elsewhere.
      setEntity(file('b'));
      setEntity(file('a'));
      expect(folder()).toBe('a');
      dispose();
    });
  });

  it('marks a move to My Drive as My Drive', () => {
    createRoot((dispose) => {
      const lastMove = createLastFolderMove(() => file('a'));
      lastMove.record(file('a'), false);

      expect(getEntityProjectId(lastMove.apply(file('a')))).toBe(false);
      dispose();
    });
  });

  it('leaves an entity without a folder field as it is', () => {
    createRoot((dispose) => {
      const recent: EntityData = {
        id: 'file',
        type: 'document',
        name: 'Plan',
        ownerId: 'macro|me',
      };
      const lastMove = createLastFolderMove(() => recent);
      lastMove.record(recent, 'b');

      expect(lastMove.apply(recent)).toBe(recent);
      dispose();
    });
  });
});

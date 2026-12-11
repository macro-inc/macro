import { t } from '@app/lib/i18n';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { BulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { expect, it } from 'vitest';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import { createTaskReparent } from './create-task-reparent';

type SaveInput = Parameters<BulkSaveEntityPropertiesMutation['mutateAsync']>[0];

const PARENT_TASK = SYSTEM_PROPERTY_IDS.PARENT_TASK;

const topLevel = boardEntity('top-level');
const child: TaskEntityWithProperties = boardEntity('child', [
  boardProperty(PARENT_TASK, {
    type: 'EntityReference',
    value: [{ entity_id: 'old-parent', entity_type: 'TASK' }],
  }),
]);

/** A reparent over a fake save that records its input, then settles as told. */
function setup(outcome: 'saved' | 'rejected' = 'saved') {
  const saves: SaveInput[] = [];
  const { reparent } = createTaskReparent({
    mutateAsync: async (input) => {
      saves.push(input);
      if (outcome === 'rejected') throw new Error('Forbidden');
    },
  });
  return { reparent, saves };
}

it('saves the new parent on every task in one save', async () => {
  const { reparent, saves } = setup();

  const moved = await reparent([topLevel, child], 'new-parent');

  expect(moved).toBe(true);
  expect(saves).toHaveLength(1);
  expect(
    saves[0].properties.map((item) => ({
      entityId: item.entityId,
      entityType: item.entityType,
      apiValues: item.apiValues,
    }))
  ).toEqual(
    ['top-level', 'child'].map((entityId) => ({
      entityId,
      entityType: 'TASK',
      apiValues: {
        valueType: 'ENTITY',
        refs: [{ entity_id: 'new-parent', entity_type: 'TASK' }],
      },
    }))
  );
});

it('clears the Parent task of every task when there is no new parent', async () => {
  const { reparent, saves } = setup();

  expect(await reparent([child], undefined)).toBe(true);

  expect(saves[0].properties.map((item) => item.apiValues)).toEqual([
    { valueType: 'ENTITY', refs: null },
  ]);
});

it('saves onto the loaded Parent task row, or a placeholder when the task was loaded without it', async () => {
  const { reparent, saves } = setup();

  await reparent([topLevel, child], 'new-parent');

  expect(saves[0].properties.map((item) => item.property)).toMatchObject([
    {
      propertyId: `pending:${PARENT_TASK}`,
      propertyDefinitionId: PARENT_TASK,
      valueType: 'ENTITY',
      isMultiSelect: false,
      specificEntityType: 'TASK',
    },
    {
      propertyId: `assignment:${PARENT_TASK}`,
      propertyDefinitionId: PARENT_TASK,
      value: [{ entity_id: 'old-parent', entity_type: 'TASK' }],
    },
  ]);
});

it('resolves false and names the failure when the save is rejected', async () => {
  const { reparent, saves } = setup('rejected');

  expect(await reparent([topLevel], 'new-parent')).toBe(false);
  expect(saves[0].failureMessage).toBe(
    t('entityActions.taskReparentError', { count: 1 })
  );

  expect(await reparent([child], undefined)).toBe(false);
  expect(saves[1].failureMessage).toBe(
    t('entityActions.taskUnparentError', { count: 1 })
  );
});

it('saves nothing for an empty list', async () => {
  const { reparent, saves } = setup();

  expect(await reparent([], 'new-parent')).toBe(false);
  expect(saves).toEqual([]);
});

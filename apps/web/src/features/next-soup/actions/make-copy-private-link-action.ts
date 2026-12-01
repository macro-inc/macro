import {
  copyablePrivateLinkTarget,
  copyPrivateLink,
} from '@app/features/private-links/copy-private-link';
import type { BlockAlias, BlockName } from '@core/block';
import { buildSimpleEntityUrl } from '@core/util/url';
import type { EntityData } from '@entity';
import { blockNameToItemType } from '@service-storage/itemType';
import type { EntityActionListState } from './entity-action-context';
import { getEntityUrl, getEntityUrlId } from './make-copy-link-action';

/**
 * The private link for an entity: the item its ordinary link names, opening
 * where that link opens. Undefined with `enable-private-links` off or for an
 * entity a private link can't be made for.
 */
const targetOf = (entity: EntityData) =>
  copyablePrivateLinkTarget(
    entity.type,
    getEntityUrlId(entity),
    getEntityUrl(entity)
  );

/** Copy private link, beside Copy link wherever an entity offers it. */
export const makeCopyPrivateLinkAction = (
  options: { silent?: boolean } = {}
) => {
  const canExecute = (entity: EntityData | undefined): boolean =>
    entity !== undefined && targetOf(entity) !== undefined;

  const execute = async (entities: EntityData[]) => {
    // Only for the first entity, like Copy link: a link names one item.
    const entity = entities[0];
    const target = entity && targetOf(entity);
    if (!target) return false;
    return copyPrivateLink(target, options);
  };

  /** For a block whose entity Quick Access doesn't have, as Copy link does. */
  const blockTarget = (id: string, blockType: BlockName | BlockAlias) =>
    copyablePrivateLinkTarget(
      blockNameToItemType(blockType),
      id,
      buildSimpleEntityUrl({ id, type: blockType })
    );

  const canExecuteByBlock = (id: string, blockType: BlockName | BlockAlias) =>
    blockTarget(id, blockType) !== undefined;

  const executeByBlock = async (
    id: string,
    blockType: BlockName | BlockAlias
  ) => {
    const target = blockTarget(id, blockType);
    if (!target) return false;
    return copyPrivateLink(target, options);
  };

  // Copying leaves the selection and focus where they are.
  const executeWithSoup = (
    entities: EntityData[],
    _soup: EntityActionListState
  ) => execute(entities);

  return {
    canExecute,
    canExecuteByBlock,
    execute,
    executeByBlock,
    executeWithSoup,
  };
};

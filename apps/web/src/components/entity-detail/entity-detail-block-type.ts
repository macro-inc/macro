import type { BlockAlias, BlockName } from '@core/block';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import type { EntityDetailTarget } from './entity-detail-target';

export function entityDetailBlockType(
  target: EntityDetailTarget
): BlockName | BlockAlias | undefined {
  if (target.type !== 'document') return;

  const subType = target.subType?.type;
  const blockType = fileTypeToBlockName(
    subType === 'task' || subType === 'snippet' || subType === 'skill'
      ? subType
      : target.fileType
  );
  if (
    blockType === 'md' ||
    blockType === 'task' ||
    blockType === 'snippet' ||
    blockType === 'skill' ||
    blockType === 'canvas' ||
    blockType === 'spreadsheet' ||
    blockType === 'code' ||
    blockType === 'csv' ||
    blockType === 'image' ||
    blockType === 'pdf' ||
    blockType === 'video' ||
    blockType === 'unknown'
  ) {
    return blockType;
  }
}

/** Whether the target's detail is `MarkdownDetail`; files have their own. */
export function entityDetailOpensMarkdown(target: EntityDetailTarget) {
  const blockType = entityDetailBlockType(target);
  return (
    blockType === 'md' ||
    blockType === 'task' ||
    blockType === 'snippet' ||
    blockType === 'skill'
  );
}

/**
 * Whether the target's detail contributes a split header, so a touch host
 * shows it in a `SplitHeaderScope` like the standalone view does. Add a type
 * here once its detail renders its standalone header.
 */
export function entityDetailHostsSplitHeader(target: EntityDetailTarget) {
  const blockType = entityDetailBlockType(target);
  if (!blockType) return false;
  return (
    entityDetailOpensMarkdown(target) ||
    FILE_DETAIL_BLOCK_TYPES.includes(blockType)
  );
}

/** File details that render `FileSplitHeader` in a hosted header. */
export const FILE_DETAIL_BLOCK_TYPES: readonly (BlockName | BlockAlias)[] = [
  'code',
  'csv',
  'canvas',
  'image',
  'video',
  'pdf',
  'unknown',
];

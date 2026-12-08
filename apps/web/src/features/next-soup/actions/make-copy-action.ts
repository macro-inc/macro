import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { openFolder } from '@components/app/split-layout/open-folders';
import { canDuplicateItemType } from '@core/component/FileList/itemOperations';
import { toast } from '@core/component/Toast/Toast';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import type { EntityData } from '@entity';
import { createBulkCopyDssEntityMutation } from '@entity';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import type { EntityActionListState } from './entity-action-context';

/**
 * Opens a copy by its own identity: the source row's notifications and
 * comment target belong to the source, not to the copy.
 */
function openCopy(source: EntityData, id: string) {
  const manager = globalSplitManager();
  if (source.type === 'project') {
    openFolder(manager, id, { newSplit: false });
    return;
  }
  const options = { activate: true, referredFrom: null };
  if (source.type === 'document') {
    const type = fileTypeToBlockName(source.subType?.type ?? source.fileType);
    manager?.openWithSplit({ type, id }, options);
  } else if (source.type === 'chat' || source.type === 'database') {
    manager?.openWithSplit({ type: source.type, id }, options);
  }
}

export const makeCopyAction = () => {
  const bulkCopyMutation = createBulkCopyDssEntityMutation();

  // The types the copy mutation duplicates; it rejects any other.
  // Project-backed folders represent native Projects (with tasks/time/CRM) and
  // cannot be duplicated as plain folders.
  const canExecute = (entity: EntityData): boolean =>
    !(entity.type === 'project' && entity.initiativeId) &&
    (entity.type === 'document' ||
      entity.type === 'chat' ||
      entity.type === 'project' ||
      entity.type === 'database') &&
    canDuplicateItemType(entity.type);

  const execute = async (entities: EntityData[]) => {
    let copies: { source: EntityData; id: string }[];
    try {
      ({ copies } = await bulkCopyMutation.mutateAsync({
        entities,
        name: (name) => name,
      }));
    } catch {
      toast.failure(
        t('entityActions.toastCopyFailed', { count: entities.length }),
        entities.some((entity) => entity.type === 'project')
          ? { subtext: t('entityActions.folderDuplicateLimitHint') }
          : undefined
      );
      return;
    }
    // The copy can land where the list doesn't show it: offer to open it.
    const [only] = copies;
    const open = only && copies.length === 1 ? only : undefined;
    const toastId = toast.success(
      entities.length > 1
        ? t('entityActions.toastCopiedCount', { count: entities.length })
        : t('entityActions.toastCopied'),
      open && {
        dismissStyle: 'icon',
        actions: [
          {
            label: t('entityActions.open'),
            icon: ArrowSquareOutIcon,
            trailingIcon: true,
            onClick: () => {
              if (toastId !== undefined) toast.dismiss(toastId);
              openCopy(open.source, open.id);
            },
          },
        ],
      }
    );
  };

  const executeWithSoup = async (
    entities: EntityData[],
    soup: EntityActionListState
  ) => {
    await execute(entities);
    soup.selection.clear();
  };

  return { canExecute, execute, executeWithSoup };
};

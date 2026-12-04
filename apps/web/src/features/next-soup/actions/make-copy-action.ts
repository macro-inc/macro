import { t } from '@app/lib/i18n';
import { canDuplicateItemType } from '@core/component/FileList/itemOperations';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { createBulkCopyDssEntityMutation } from '@entity';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import { openEntityInSplitFromUnifiedList } from '../utils';
import type { EntityActionListState } from './entity-action-context';

export const makeCopyAction = () => {
  const bulkCopyMutation = createBulkCopyDssEntityMutation();

  // The types the copy mutation duplicates; it rejects any other.
  const canExecute = (entity: EntityData): boolean =>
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
              fireAndForget(
                openEntityInSplitFromUnifiedList(
                  { ...open.source, id: open.id },
                  {}
                ),
                'entity-actions'
              );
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

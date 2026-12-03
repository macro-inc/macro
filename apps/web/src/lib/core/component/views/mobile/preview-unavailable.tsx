import { t } from '@app/lib/i18n';
import type { BlockTool } from '@components/app/block-tool';
import { MobileBlockHeader } from '@components/app/mobile-header/mobile-block-header';
import type { FileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import type { BlockAlias, BlockName } from '@core/block';
import { getPermissions } from '@core/component/SharePermissions';
import { getShareDrawerRecipientInput } from '@core/component/TopBar/ShareButton';
import { useShareModal } from '@core/component/TopBar/shareModal';
import IconShared from '@icon/share.svg';
import { queryReadyGate } from '@queries/gate';
import { useItemRawName } from '@queries/preview';
import {
  useDocumentAccessLevelQuery,
  useDocumentMetadataQuery,
} from '@queries/storage/document-metadata';
import type { ParentProps } from 'solid-js';

const OPS: FileOperation[] = [
  { op: 'rename' },
  { op: 'moveToProject' },
  { op: 'delete' },
];

/**
 * A file that can't be shown on touch, yet or at all: the phone header with
 * the file's name and its menu, over the panel that says why.
 */
export function MobilePreviewUnavailable(
  props: ParentProps<{
    documentId: string;
    entityKind: BlockName | BlockAlias;
  }>
) {
  const metadata = useDocumentMetadataQuery(() => props.documentId);
  const accessLevel = useDocumentAccessLevelQuery(() => props.documentId);
  const liveName = useItemRawName(() => ({
    id: props.documentId,
    type: 'document',
  }));
  const document = () => (queryReadyGate(metadata) ? metadata.data : undefined);
  const name = () => liveName() ?? document()?.documentName ?? '';
  const permissions = () =>
    getPermissions(queryReadyGate(accessLevel) ? accessLevel.data : undefined);
  const openShare = useShareModal(() => {
    const loaded = document();
    if (!loaded) return undefined;
    return {
      id: props.documentId,
      blockAlias: props.entityKind,
      itemType: 'document',
      name: name(),
      userPermissions: permissions(),
      owner: loaded.owner,
    };
  });
  const share: BlockTool = {
    group: 'sharing',
    label: () => t('entityActions.share'),
    icon: IconShared,
    action: openShare,
    focusTarget: getShareDrawerRecipientInput,
  };

  return (
    <>
      <MobileBlockHeader
        id={props.documentId}
        name={name()}
        entityKind={props.entityKind}
        permissions={permissions()}
        iconType={document()?.fileType ?? 'unknown'}
        menuTools={[share]}
        ops={OPS}
      />
      {props.children}
    </>
  );
}

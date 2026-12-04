import { t } from '@app/lib/i18n';
import type { BlockTool } from '@components/app/block-tool';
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

/** The menu operations of a file that can't be shown. */
export const PREVIEW_UNAVAILABLE_OPS: FileOperation[] = [
  { op: 'rename' },
  { op: 'moveToProject' },
  { op: 'delete' },
];

/**
 * The name, access and Share action of a file that can't be shown, read from
 * its metadata and access queries, since its block's load brought neither.
 */
export function usePreviewUnavailableHeader(props: {
  documentId: string;
  entityKind: BlockName | BlockAlias;
}) {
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
  return { document, name, permissions, share };
}

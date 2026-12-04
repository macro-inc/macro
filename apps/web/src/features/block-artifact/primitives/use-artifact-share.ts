import { t } from '@app/lib/i18n';
import { useShareModal } from '@core/component/TopBar/shareModal';
import { blockMetadataSignal } from '@core/signal/load';
import { useGetPermissions } from '@core/signal/permissions';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { createComponent } from 'solid-js';
import { ArtifactAccessTab } from '../components/access-tab';

/**
 * An opener for the artifact's share dialog, with its Access tab: open on
 * that tab on phones when `onAccess`, as the pending-approval bar does.
 */
export function useArtifactShare(documentId: string, onAccess = false) {
  const name = useBlockDocumentName();
  const permissions = useGetPermissions();
  return useShareModal(() => ({
    id: documentId,
    blockAlias: 'artifact',
    itemType: 'document',
    name: name() ?? '',
    userPermissions: permissions(),
    owner: blockMetadataSignal()?.owner,
    accessTab: {
      label: t('artifactAccess.tab'),
      content: () => createComponent(ArtifactAccessTab, { documentId }),
      initial: onAccess,
    },
  }));
}

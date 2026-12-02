import { routineContent } from '@app/features/routines/routine-navigation';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useShareModal } from '@core/component/TopBar/shareModal';
import { blockMetadataSignal } from '@core/signal/load';
import { useGetPermissions } from '@core/signal/permissions';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { createComponent } from 'solid-js';
import { ArtifactAccessTab } from '../components/access-tab';

const OPEN_BESIDE = {
  preferNewSplit: true,
  activate: true,
  referredFrom: null,
} as const;

function openDatabase(databaseId: string) {
  globalSplitManager()?.openWithSplit(
    { type: 'database', id: databaseId },
    OPEN_BESIDE
  );
}

function openRoutine(routineId: string) {
  globalSplitManager()?.openWithSplit(routineContent(routineId), OPEN_BESIDE);
}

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
      content: () =>
        createComponent(ArtifactAccessTab, {
          documentId,
          onOpenDatabase: openDatabase,
          onOpenRoutine: openRoutine,
        }),
      initial: onAccess,
    },
  }));
}

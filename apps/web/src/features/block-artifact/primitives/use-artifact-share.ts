import { t } from '@app/lib/i18n';
import { useShareModal } from '@core/component/TopBar/shareModal';
import { blockMetadataSignal } from '@core/signal/load';
import { useGetPermissions } from '@core/signal/permissions';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { createComponent } from 'solid-js';
import { ArtifactGallerySwitch } from '../components/gallery-switch';
import { useArtifact } from '../queries/artifact';
import { sharesData, useSharedReads } from '../queries/shared-reads';

/**
 * An opener for the artifact's share dialog. For its owner on a team it
 * carries the team gallery switch, because listing shares the artifact with
 * the team. What the page uses and its owner's approvals live in the
 * artifact's Details side panel instead (`ArtifactAccessSections`).
 */
export function useArtifactShare(documentId: string) {
  const name = useBlockDocumentName();
  const permissions = useGetPermissions();
  const overview = useSharedReads(() => documentId);
  const artifact = useArtifact(() => documentId);
  const team = useCurrentTeamQuery(() => true);

  const reads = () => (overview.isPending ? undefined : overview.data);
  const galleryShown = () =>
    reads()?.callerIsOwner === true && !team.isPending && !!team.data;
  const showsData = () =>
    (!artifact.isPending && !!artifact.data?.current.declares.database) ||
    sharesData(reads());

  return useShareModal(() => ({
    id: documentId,
    blockAlias: 'artifact',
    itemType: 'document',
    name: name() ?? '',
    userPermissions: permissions(),
    owner: blockMetadataSignal()?.owner,
    accessTab: galleryShown()
      ? {
          label: t('artifactAccess.galleryHeading'),
          content: () =>
            createComponent(ArtifactGallerySwitch, {
              documentId,
              get sharesData() {
                return showsData();
              },
            }),
        }
      : undefined,
  }));
}

import { t } from '@app/lib/i18n';
import { ToggleSwitch } from '@ui';
import { useGalleryListing, useSetGalleryListing } from '../queries/gallery';

/**
 * The owner's switch for listing the artifact in their team's gallery, in
 * its share dialog: listing shares it with the team at Can view. It says so,
 * and that the team then also sees the data it shows when it shows any.
 */
export function ArtifactGallerySwitch(props: {
  documentId: string;
  sharesData: boolean;
}) {
  const listing = useGalleryListing(
    () => props.documentId,
    () => true
  );
  const setListing = useSetGalleryListing();
  const listed = () =>
    setListing.isPending
      ? (setListing.variables?.listed ?? false)
      : !listing.isPending && listing.data === true;

  return (
    <div class="flex flex-col gap-1 p-4 text-sm text-ink">
      <ToggleSwitch
        label={t('artifactAccess.galleryListed')}
        size="md"
        checked={listed()}
        disabled={listing.isPending || setListing.isPending}
        onChange={(checked) =>
          setListing.mutate({ documentId: props.documentId, listed: checked })
        }
      />
      <p class="text-xs text-ink-muted">
        {props.sharesData
          ? t('artifactAccess.galleryBodyData')
          : t('artifactAccess.galleryBody')}
      </p>
    </div>
  );
}

import { t } from '@app/lib/i18n';
import { EntityPickerDialog } from '@core/component/EntityPickerDialog';
import type { ManagedDialogProps } from '@ui';

/** The artifact someone picked to embed. */
export type PickedArtifact = { id: string; name: string };

export type ArtifactPickerDialogProps = ManagedDialogProps & {
  onPick: (artifact: PickedArtifact) => void;
};

/**
 * Find an artifact to embed: the mention menu's document search, narrowed to
 * artifacts.
 */
export function ArtifactPickerDialog(props: ArtifactPickerDialogProps) {
  return (
    <EntityPickerDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      labels={{
        get title() {
          return t('artifacts.embedPickTitle');
        },
        get search() {
          return t('artifacts.embedSearch');
        },
        get searching() {
          return t('artifacts.embedSearching');
        },
        get noResults() {
          return t('artifacts.embedNoResults');
        },
        get loadMore() {
          return t('artifacts.embedLoadMore');
        },
      }}
      buckets={['document']}
      accepts={(entity) =>
        entity.type === 'document' && entity.fileType === 'artifact'
      }
      onPick={(entity) => props.onPick({ id: entity.id, name: entity.name })}
    />
  );
}

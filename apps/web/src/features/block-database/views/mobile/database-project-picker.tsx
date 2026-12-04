import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import type { DatabaseMentionPickerProps } from '../../../database/components/grid-cell';
import { ProjectSelector } from '../shared/project-selector';

/** A Projects cell's picker on touch: a picker sheet, as a task's Project field opens. */
export function MobileDatabaseProjectPicker(props: DatabaseMentionPickerProps) {
  return (
    <PickerSheet.Root open onCancel={() => props.onClose()}>
      <PickerSheet.Header
        title={t('viewMenus.project')}
        onDone={() => props.onClose()}
      />
      <PickerSheet.Body>
        <ProjectSelector {...props} fillHeight />
      </PickerSheet.Body>
    </PickerSheet.Root>
  );
}

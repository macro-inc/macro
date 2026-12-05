import { t } from '@app/lib/i18n';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button } from '@ui';
import type { TemplateDeleteActionProps } from '../../template-delete-action';

export function MobileTemplateDeleteAction(props: TemplateDeleteActionProps) {
  return (
    <Button
      variant="secondary"
      size="icon-sm"
      aria-label={t('create.taskTemplateDelete')}
      tooltip={t('create.taskTemplateDelete')}
      disabled={props.disabled}
      onClick={props.onDelete}
    >
      <TrashIcon class="size-4 shrink-0" />
    </Button>
  );
}

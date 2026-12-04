import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import type { TemplateDeleteActionProps } from '../template-delete-action';

export function TemplateDeleteActionView(props: TemplateDeleteActionProps) {
  return (
    <Button
      variant="secondary"
      size="xs"
      disabled={props.disabled}
      onClick={props.onDelete}
    >
      {t('create.taskTemplateDelete')}
    </Button>
  );
}

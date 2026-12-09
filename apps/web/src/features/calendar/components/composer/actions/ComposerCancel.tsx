import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { composerFieldButtonClasses } from '../parts/ComposerFieldRow';

export function ComposerCancel(props: { onCancel: () => void; f3?: boolean }) {
  const model = useCalendarComposer();
  return (
    <Button
      variant="ghost"
      size="md"
      class={props.f3 ? composerFieldButtonClasses() : undefined}
      disabled={model.formIsDisabled()}
      onClick={props.onCancel}
    >
      {t('common.cancel')}
    </Button>
  );
}

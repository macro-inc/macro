import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Dropdown } from '@ui';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from '../parts/ComposerMenu';

export function ComposerBusy() {
  const model = useCalendarComposer();
  return (
    <Dropdown placement="bottom-start">
      <ComposerMenuTrigger
        label={t('calendar.composerAvailability')}
        row
        disabled={model.transparencyIsDisabled()}
        field
      >
        {model.transparency() === 'transparent'
          ? t('calendar.free')
          : t('calendar.busy')}
      </ComposerMenuTrigger>
      <ComposerMenuContent>
        <Dropdown.RadioGroup
          value={model.transparency() ?? 'opaque'}
          onChange={(value) => {
            if (value !== 'opaque' && value !== 'transparent') return;
            const interaction = beginInteraction(
              'calendar.composer.availability.select'
            );
            try {
              model.setTransparency(value);
            } finally {
              interaction.end();
            }
          }}
        >
          <Dropdown.RadioItem value="opaque" closeOnSelect>
            {t('calendar.busy')}
            <ComposerMenuCheck />
          </Dropdown.RadioItem>
          <Dropdown.RadioItem value="transparent" closeOnSelect>
            {t('calendar.free')}
            <ComposerMenuCheck />
          </Dropdown.RadioItem>
        </Dropdown.RadioGroup>
      </ComposerMenuContent>
    </Dropdown>
  );
}

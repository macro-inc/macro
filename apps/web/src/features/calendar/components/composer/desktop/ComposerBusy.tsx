import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Dropdown, MenuLayer } from '@ui';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';

export function ComposerBusy() {
  const model = useCalendarComposer();
  return (
    <Dropdown placement="bottom-start">
      <Dropdown.Trigger
        variant="value"
        finish="flat"
        size="md"
        disabled={model.transparencyIsDisabled()}
        aria-label={t('calendar.composerAvailability')}
      >
        {model.transparency() === 'transparent'
          ? t('calendar.free')
          : t('calendar.busy')}
        <CaretDownIcon class="size-3.5" />
      </Dropdown.Trigger>
      <MenuLayer>
        <Dropdown.Content
          onPointerDownOutside={closeMenuWithoutCreatingEvent}
          portalScope="local"
          class="min-w-[max(10rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
        >
          <Dropdown.Group>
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
              <Dropdown.RadioItem
                value="opaque"
                closeOnSelect
                class={
                  model.transparency() !== 'transparent'
                    ? 'bg-ink/6'
                    : undefined
                }
              >
                {t('calendar.busy')}
                <Dropdown.ItemIndicator>
                  <CheckIcon class="size-4 text-ink-muted" />
                </Dropdown.ItemIndicator>
              </Dropdown.RadioItem>
              <Dropdown.RadioItem
                value="transparent"
                closeOnSelect
                class={
                  model.transparency() === 'transparent'
                    ? 'bg-ink/6'
                    : undefined
                }
              >
                {t('calendar.free')}
                <Dropdown.ItemIndicator>
                  <CheckIcon class="size-4 text-ink-muted" />
                </Dropdown.ItemIndicator>
              </Dropdown.RadioItem>
            </Dropdown.RadioGroup>
          </Dropdown.Group>
        </Dropdown.Content>
      </MenuLayer>
    </Dropdown>
  );
}

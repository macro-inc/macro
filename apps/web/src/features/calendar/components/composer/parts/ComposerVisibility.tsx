import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Dropdown, MenuLayer, Tooltip } from '@ui';
import { For } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';

const VALUES = ['default', 'public', 'private'] as const;

export function ComposerVisibility(props: { size?: 'sm' | 'md' } = {}) {
  const model = useCalendarComposer();
  const reason = () => model.options.visibilityReadOnlyReason;
  const labels = {
    get default() {
      return t('calendar.visibilityDefault');
    },
    get public() {
      return t('calendar.visibilityPublic');
    },
    get private() {
      return t('calendar.visibilityPrivate');
    },
  };
  const displayedVisibility = () => {
    const visibility = model.visibility();
    return visibility === 'confidential' ? 'private' : visibility;
  };
  const label = () => {
    if (model.options.visibilityReadOnlyReason) return t('calendar.visibility');
    const value = displayedVisibility();
    return value ? labels[value] : t('calendar.visibility');
  };
  return (
    <Dropdown placement="bottom-start">
      <Tooltip label={reason() ?? ''} disabled={!reason()}>
        <Dropdown.Trigger
          variant="value"
          finish="flat"
          size={props.size ?? 'sm'}
          disabled={model.visibilityIsDisabled()}
          aria-label={t('calendar.visibility')}
        >
          <span>{label()}</span>
          <CaretDownIcon class="size-3" />
        </Dropdown.Trigger>
      </Tooltip>
      <MenuLayer>
        <Dropdown.Content
          onPointerDownOutside={closeMenuWithoutCreatingEvent}
          portalScope="local"
          class="min-w-[max(12rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
        >
          <Dropdown.Group>
            <Dropdown.RadioGroup
              value={displayedVisibility()}
              onChange={(value) => {
                const visibility = VALUES.find((choice) => choice === value);
                if (!visibility) return;
                const interaction = beginInteraction(
                  'calendar.composer.visibility.select'
                );
                try {
                  model.setVisibility(visibility);
                } finally {
                  interaction.end();
                }
              }}
            >
              <For each={VALUES}>
                {(value) => (
                  <Dropdown.RadioItem
                    value={value}
                    closeOnSelect
                    class={
                      displayedVisibility() === value ? 'bg-ink/6' : undefined
                    }
                  >
                    <span class="flex-1">{labels[value]}</span>
                    <Dropdown.ItemIndicator>
                      <CheckIcon class="size-4 text-ink-muted" />
                    </Dropdown.ItemIndicator>
                  </Dropdown.RadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
          </Dropdown.Group>
        </Dropdown.Content>
      </MenuLayer>
    </Dropdown>
  );
}

import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { createWritableMemo } from '@solid-primitives/memo';
import { Dropdown, MenuLayer } from '@ui';
import { batch, For, on, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { recurrencePresetsFor } from '../../../utils/recurrence';
import { CustomRecurrenceDialog } from './CustomRecurrenceDialog';

export function ComposerRecurrence(props: { size?: 'sm' | 'md' } = {}) {
  const model = useCalendarComposer();
  const when = model.when;
  const disabled = () => model.fieldIsDisabled('recurrence');
  // Permission changes close the dialog and discard its uncommitted draft.
  const [customOpen, setCustomOpen] = createWritableMemo(
    on(disabled, () => false)
  );
  const customSeed = () =>
    recurrencePresetsFor(model.controller.startForRecurrence()).find(
      (preset) => preset.id === model.controller.recurrenceChoice()
    )?.config ?? model.controller.customConfig();
  return (
    <>
      <Dropdown
        placement="bottom-start"
        open={when.state.active === 'repeat'}
        onOpenChange={(open) => {
          const interaction = open
            ? beginInteraction('calendar.composer.repeat.open')
            : undefined;
          try {
            if (open) when.open('repeat');
            else when.close('repeat');
          } finally {
            interaction?.end();
          }
        }}
      >
        <Dropdown.Trigger
          variant="value"
          finish="flat"
          size={props.size ?? 'sm'}
          aria-label={t('calendar.composerRepeats')}
          disabled={model.fieldIsDisabled('recurrence')}
        >
          <span>{model.controller.selectedRecurrenceOption().label}</span>
          <CaretDownIcon class="size-3.5" />
        </Dropdown.Trigger>
        <MenuLayer>
          <Dropdown.Content
            portalScope="local"
            class="min-w-[max(12rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
            onPointerDownOutside={closeMenuWithoutCreatingEvent}
          >
            <Dropdown.Group>
              <Dropdown.RadioGroup
                value={model.controller.recurrenceChoice()}
                onChange={(value) => {
                  if (!disabled())
                    model.controller.changeRecurrenceChoice(value);
                }}
              >
                <For
                  each={model.controller
                    .recurrenceOptions()
                    .filter((option) => option.value !== 'custom')}
                >
                  {(option) => (
                    <Dropdown.RadioItem
                      value={option.value}
                      disabled={disabled()}
                      closeOnSelect
                      class={
                        model.controller.recurrenceChoice() === option.value
                          ? 'bg-ink/6'
                          : undefined
                      }
                    >
                      <span class="flex-1">{option.label}</span>
                      <Dropdown.ItemIndicator>
                        <CheckIcon class="size-4 text-ink-muted" />
                      </Dropdown.ItemIndicator>
                    </Dropdown.RadioItem>
                  )}
                </For>
              </Dropdown.RadioGroup>
              <Dropdown.Item
                disabled={disabled()}
                onSelect={() => setCustomOpen(true)}
              >
                {t('calendar.customRepeat')}
              </Dropdown.Item>
            </Dropdown.Group>
          </Dropdown.Content>
        </MenuLayer>
      </Dropdown>
      <Show when={customOpen() && !disabled()}>
        <CustomRecurrenceDialog
          value={customSeed()}
          start={model.controller.startForRecurrence()}
          allDay={model.state().allDay}
          disabled={disabled()}
          onClose={() => setCustomOpen(false)}
          onChange={(config) =>
            batch(() => {
              model.controller.changeRecurrenceChoice('custom');
              model.controller.setCustomConfig(config);
            })
          }
        />
      </Show>
    </>
  );
}

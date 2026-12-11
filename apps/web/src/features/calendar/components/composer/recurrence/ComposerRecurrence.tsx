import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { createWritableMemo } from '@solid-primitives/memo';
import { Dropdown } from '@ui';
import { batch, For, on, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from '../parts/ComposerMenu';
import { CustomRecurrenceDialog } from './CustomRecurrenceDialog';

export function ComposerRecurrence() {
  const model = useCalendarComposer();
  const when = model.when;
  const disabled = () => model.fieldIsDisabled('recurrence');
  // Permission changes close the dialog and discard its uncommitted draft.
  const [customOpen, setCustomOpen] = createWritableMemo(
    on(disabled, () => false)
  );
  const customSeed = () =>
    model.controller
      .recurrencePresets()
      .find((preset) => preset.id === model.controller.recurrenceChoice())
      ?.config ?? model.controller.customConfig();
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
        <ComposerMenuTrigger
          label={t('calendar.composerRepeats')}
          disabled={model.fieldIsDisabled('recurrence')}
        >
          <span>{model.controller.selectedRecurrenceOption().label}</span>
        </ComposerMenuTrigger>
        <ComposerMenuContent>
          <Dropdown.RadioGroup
            value={model.controller.recurrenceChoice()}
            onChange={(value) => {
              if (!disabled()) model.controller.changeRecurrenceChoice(value);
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
                >
                  <span class="flex-1">{option.label}</span>
                  <ComposerMenuCheck />
                </Dropdown.RadioItem>
              )}
            </For>
          </Dropdown.RadioGroup>
          <Dropdown.Item
            disabled={disabled()}
            onSelect={() => {
              // The composer holds its clock while the dialog stages days in it.
              when.open('custom-repeat');
              setCustomOpen(true);
            }}
          >
            {t('calendar.customRepeat')}
          </Dropdown.Item>
        </ComposerMenuContent>
      </Dropdown>
      <Show when={customOpen() && !disabled()}>
        <CustomRecurrenceDialog
          value={customSeed()}
          start={model.controller.startForRecurrence()}
          allDay={model.state().allDay}
          describe={model.controller.describeRecurrence}
          disabled={disabled()}
          onClose={() => {
            setCustomOpen(false);
            when.close('custom-repeat');
          }}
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

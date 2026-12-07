import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Dropdown, Tooltip } from '@ui';
import { For } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from './ComposerMenu';

const VALUES = ['default', 'public', 'private'] as const;

export function ComposerVisibility() {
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
      <Tooltip label={reason() ?? ''} disabled={!reason()} class="flex">
        <ComposerMenuTrigger
          label={t('calendar.visibility')}
          row
          disabled={model.visibilityIsDisabled()}
          field
        >
          {label()}
        </ComposerMenuTrigger>
      </Tooltip>
      <ComposerMenuContent>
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
              <Dropdown.RadioItem value={value} closeOnSelect>
                <span class="flex-1">{labels[value]}</span>
                <ComposerMenuCheck />
              </Dropdown.RadioItem>
            )}
          </For>
        </Dropdown.RadioGroup>
      </ComposerMenuContent>
    </Dropdown>
  );
}

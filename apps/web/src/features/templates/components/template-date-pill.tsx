import { formatLocale, t } from '@app/lib/i18n';
import FlagIcon from '@icon/system/regular/flag.svg';
import { Property } from '@property/property';
import type { DateProperty } from '@property/types';
import { Tooltip } from '@ui';
import { Show } from 'solid-js';
import type {
  TemplateDateDefaults,
  TemplateDateField,
} from '../primitives/date-defaults';
import { templateDateRuleLabel } from '../primitives/date-search';
import { TemplateDateEditor } from '../template-date-editor';

export type TemplateDatePillProps = {
  property: DateProperty;
  field: TemplateDateField;
  defaults: TemplateDateDefaults;
  disabled?: boolean;
  anchorLabel?: string;
};

/** The existing property surface, with flat fixed-date and relative-rule choices. */
export function TemplateDatePill(props: TemplateDatePillProps) {
  const rule = () => props.defaults.dates()?.[props.field];
  const label = () => {
    const value = rule();
    if (value?.type !== 'relative') return '';
    if (props.anchorLabel) {
      return t('create.templateNamedOffset', {
        count: Math.abs(value.days),
        anchor: props.anchorLabel,
        offset: new Intl.NumberFormat(formatLocale(), {
          signDisplay: 'always',
        }).format(value.days),
      });
    }
    const anchor =
      props.field === 'due' &&
      !props.defaults.dueFromApplyDate &&
      props.defaults.resolved().start
        ? 'start'
        : 'today';
    return templateDateRuleLabel(
      value,
      anchor,
      Intl.DateTimeFormat().resolvedOptions().timeZone
    );
  };
  const compactLabel = () => {
    const value = rule();
    if (value?.type !== 'relative') return '';
    const fromStart =
      props.field === 'due' &&
      !props.defaults.dueFromApplyDate &&
      props.defaults.resolved().start;
    if (value.days === 0 && !fromStart && !props.anchorLabel)
      return t('calendar.today');
    const weeks = value.days !== 0 && value.days % 7 === 0;
    const offset = new Intl.NumberFormat(formatLocale(), {
      style: 'unit',
      unit: weeks ? 'week' : 'day',
      unitDisplay: 'narrow',
      signDisplay: 'always',
    }).format(weeks ? value.days / 7 : value.days);
    const anchor = props.anchorLabel ?? (fromStart ? t('taskDates.start') : '');
    return anchor ? `${offset} · ${anchor}` : offset;
  };
  return (
    <Property.Root property={props.property} canEdit={!props.disabled}>
      <Tooltip label={label()} disabled={!label()}>
        <Property.Pill variant="secondary" size="xs">
          <Show
            when={props.field === 'due'}
            fallback={<Property.Icon property={props.property} />}
          >
            <FlagIcon class="size-3.5 shrink-0" />
          </Show>
          <span>{props.property.displayName}</span>
          <Show when={compactLabel()}>{(text) => <span>{text()}</span>}</Show>
          <Show when={props.property.value && !compactLabel()}>
            <span class="text-ink-muted">
              <Property.Text property={props.property} hideIcon />
            </span>
          </Show>
          <Property.Caret />
        </Property.Pill>
      </Tooltip>
      <TemplateDateEditor {...props} />
    </Property.Root>
  );
}

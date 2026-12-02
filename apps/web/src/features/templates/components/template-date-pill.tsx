import { formatLocale, t } from '@app/lib/i18n';
import { Property } from '@property/property';
import type { DateProperty } from '@property/types';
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
  return (
    <Property.Root property={props.property} canEdit={!props.disabled}>
      <Property.Pill variant="secondary" size="xs">
        <Property.Icon property={props.property} />
        <span>{props.property.displayName}</span>
        <Show when={label()}>{(text) => <span>{text()}</span>}</Show>
        <Show when={props.property.value}>
          <span class="text-ink-muted">
            <Property.Text property={props.property} hideIcon />
          </span>
        </Show>
        <Property.Caret />
      </Property.Pill>
      <TemplateDateEditor {...props} />
    </Property.Root>
  );
}

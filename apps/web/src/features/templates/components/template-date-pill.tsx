import { formatLocale, t } from '@app/lib/i18n';
import { Property } from '@property/property';
import type { DateProperty } from '@property/types';
import { Tooltip } from '@ui';
import { Show } from 'solid-js';
import type {
  TemplateDateDefaults,
  TemplateDateField,
} from '../primitives/date-defaults';
import {
  type TemplateDateAnchor,
  templateDateCompactLabel,
  templateDateRuleLabel,
} from '../primitives/date-search';
import { TemplateDateEditor } from '../template-date-editor';

export type TemplateDatePillProps = {
  property: DateProperty;
  field: TemplateDateField;
  defaults: TemplateDateDefaults;
  disabled?: boolean;
  anchorLabel?: string;
};

/** Compact values keep the paired controls readable; menus and tooltips explain their rules. */
export function TemplateDatePill(props: TemplateDatePillProps) {
  const rule = () => props.defaults.dates()?.[props.field];
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const anchor = (): TemplateDateAnchor =>
    props.field === 'due' &&
    !props.defaults.dueFromApplyDate &&
    props.defaults.resolved().start
      ? 'start'
      : 'today';
  const fullLabel = () => {
    const value = rule();
    if (!value) return '';
    if (value.type === 'relative' && props.anchorLabel)
      return t('create.templateNamedOffset', {
        count: Math.abs(value.days),
        anchor: props.anchorLabel,
        offset: new Intl.NumberFormat(formatLocale(), {
          signDisplay: 'always',
        }).format(value.days),
      });
    return templateDateRuleLabel(value, anchor(), timeZone);
  };
  const valueLabel = () => {
    const value = rule();
    if (!value) return '';
    return value.type === 'relative'
      ? templateDateCompactLabel(value, anchor())
      : templateDateRuleLabel(value, anchor(), timeZone);
  };
  // The face of the composer's date pills (`PropertyValuePill`, secondary
  // xs with a Start or Due prefix); the tooltip explains the date's rule.
  const prefix = () =>
    props.field === 'start' ? t('taskDates.start') : t('taskDates.due');
  return (
    <Property.Root property={props.property} canEdit={!props.disabled}>
      <Tooltip label={fullLabel()} disabled={!fullLabel()}>
        <Property.Pill variant="secondary" size="xs">
          <span class="inline-flex min-w-0 items-center gap-1">
            <Show
              when={rule() || props.property.value}
              fallback={
                <Property.Empty
                  propertyDefinitionId={props.property.propertyDefinitionId}
                  label={prefix()}
                  iconClass="size-3 touch:size-4 shrink-0"
                />
              }
            >
              <Property.Icon
                property={props.property}
                class="size-3 touch:size-4 shrink-0"
              />
              <span class="shrink-0 text-ink-muted">{prefix()}</span>
              <Property.Text
                property={props.property}
                text={valueLabel() || undefined}
                class="min-w-0 max-w-60"
                hideIcon
              />
            </Show>
          </span>
          <Property.Caret />
        </Property.Pill>
      </Tooltip>
      <TemplateDateEditor {...props} />
    </Property.Root>
  );
}

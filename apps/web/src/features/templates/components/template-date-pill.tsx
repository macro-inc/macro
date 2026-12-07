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
  return (
    <Property.Root property={props.property} canEdit={!props.disabled}>
      <Tooltip label={fullLabel()} disabled={!fullLabel()}>
        <Property.Pill variant="outline" size="xs">
          <span class="inline-flex min-w-0 items-center gap-1">
            <Show
              when={rule() || props.property.value}
              fallback={
                <Property.Empty
                  propertyDefinitionId={props.property.propertyDefinitionId}
                  label={props.property.displayName}
                />
              }
            >
              <Show
                when={props.field === 'due'}
                fallback={<Property.Icon property={props.property} />}
              >
                <FlagIcon class="size-3 shrink-0" />
              </Show>
              <Property.Text
                property={props.property}
                text={valueLabel() || undefined}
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

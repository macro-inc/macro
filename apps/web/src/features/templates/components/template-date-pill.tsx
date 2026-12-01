import { formatLocale, t } from '@app/lib/i18n';
import { Property } from '@property/property';
import type { DateProperty } from '@property/types';
import { Show } from 'solid-js';
import type {
  TemplateDateDefaults,
  TemplateDateField,
} from '../primitives/date-defaults';
import { TemplateDateEditor } from '../template-date-editor';

export type TemplateDatePillProps = {
  property: DateProperty;
  field: TemplateDateField;
  defaults: TemplateDateDefaults;
  disabled?: boolean;
  anchorLabel?: string;
};

/** The existing property picker surface, with fixed and relative choices side by side. */
export function TemplateDatePill(props: TemplateDatePillProps) {
  const rule = () => props.defaults.dates()?.[props.field];
  const label = () => {
    const value = rule();
    if (value?.type !== 'relative') return props.property.displayName;
    return t(
      props.anchorLabel
        ? 'create.templateNamedOffset'
        : props.field === 'start'
          ? 'create.templateStartOffset'
          : 'create.templateDueOffset',
      {
        count: Math.abs(value.days),
        anchor: props.anchorLabel ?? '',
        offset: new Intl.NumberFormat(formatLocale(), {
          signDisplay: 'always',
        }).format(value.days),
      }
    );
  };
  return (
    <Property.Root property={props.property} canEdit={!props.disabled}>
      <Property.Pill variant="secondary" size="xs">
        <Property.Icon property={props.property} />
        <span>{label()}</span>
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

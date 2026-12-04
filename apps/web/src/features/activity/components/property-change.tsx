import { PropertyValueIcon } from '@property/component/propertyValue/PropertyValueIcon';
import { TagDot } from '@property/tags/TagDot';
import type { PropertyDefinitionDomain } from '@property/types';
import { cn, Tooltip } from '@ui';
import { For, Show } from 'solid-js';
import type { ActivityAction } from '../core/event';
import {
  propertyValueLabel,
  type SelectOptionEntry,
  selectOptionEntries,
} from '../queries/property-value';

export type PropertyChangedAction = Extract<
  ActivityAction,
  { kind: 'property-changed' }
>;

/** Whether either side of a change holds more than one option. */
export function hasSeveralOptions(
  action: PropertyChangedAction,
  definition: PropertyDefinitionDomain | undefined
): boolean {
  return [action.from, action.to].some(
    (raw) => (selectOptionEntries(raw, definition)?.length ?? 0) > 1
  );
}

function changeSides(
  action: PropertyChangedAction,
  definition: PropertyDefinitionDomain | undefined,
  valueLabel: ((raw: unknown) => string | undefined) | undefined
) {
  const label = (raw: unknown) =>
    valueLabel?.(raw) ?? propertyValueLabel(raw, definition);
  const cleared = action.to === null || action.to === undefined;
  return {
    cleared,
    from: label(action.from) !== undefined,
    to: !cleared && label(action.to) !== undefined,
  };
}

/**
 * "changed Status: In Progress → Completed" — the property-changed verb
 * phrase with the definition name and value labels resolved. Select values
 * render as the property system's option pills (system option icons, tag
 * colors); scalars render as text. Falls back word by word: unknown
 * definition → "a property", unlabelable values → plain "changed"/"cleared"
 * wording. `from` is rendered only when the source event carried it (most
 * producers don't yet). Stays on one line and never wraps: when it runs out
 * of room the property name truncates first (down to 3ch), then the values.
 * With `valuesBelow` it stops at the name, for a caller that lists the
 * values under the line with `PropertyChangeValues`.
 */
export function PropertyChangeText(props: {
  action: PropertyChangedAction;
  definition: PropertyDefinitionDomain | undefined;
  capitalize?: boolean;
  valueLabel?: (raw: unknown) => string | undefined;
  valuesBelow?: boolean;
}) {
  const definition = () => props.definition;
  const name = () => definition()?.displayName ?? 'a property';
  const sides = () => changeSides(props.action, definition(), props.valueLabel);
  const cleared = () => sides().cleared;
  const hasFrom = () => !props.valuesBelow && sides().from;
  const hasTo = () => !props.valuesBelow && sides().to;
  const optionIds = (raw: unknown) =>
    selectOptionEntries(raw, definition())?.map((entry) => entry.id) ?? [];
  // Each side leads with an option the other side lacks, so adding or
  // removing one option names that option rather than the oldest pick.
  const leadOf = (raw: unknown, other: unknown) => {
    const others = new Set(optionIds(other));
    return optionIds(raw).find((id) => !others.has(id));
  };

  return (
    <span class="inline-flex min-w-0 max-w-full items-center gap-1">
      <span class="shrink-0">
        {cleared()
          ? props.capitalize
            ? 'Cleared'
            : 'cleared'
          : props.capitalize
            ? 'Changed'
            : 'changed'}
      </span>
      <span class="min-w-[3ch] shrink-[1000] truncate font-medium text-ink">
        {name()}
      </span>
      <Show when={hasFrom()}>
        <span class="shrink-0">from</span>
        <PropertyValueDisplay
          raw={props.action.from}
          lead={leadOf(props.action.from, props.action.to)}
          definition={definition()}
          valueLabel={props.valueLabel}
        />
      </Show>
      <Show when={hasTo()}>
        <span class="shrink-0">to</span>
        <PropertyValueDisplay
          raw={props.action.to}
          lead={leadOf(props.action.to, props.action.from)}
          definition={definition()}
          valueLabel={props.valueLabel}
        />
      </Show>
    </span>
  );
}

/**
 * A change's values in full, a line per side ("from …", "to …"), each
 * option a pill and the pills wrapping, for under a line too narrow to
 * hold them.
 */
export function PropertyChangeValues(props: {
  action: PropertyChangedAction;
  definition: PropertyDefinitionDomain | undefined;
  valueLabel?: (raw: unknown) => string | undefined;
}) {
  const sides = () =>
    changeSides(props.action, props.definition, props.valueLabel);
  return (
    <>
      <Show when={sides().from}>
        <span class="flex min-w-0 flex-wrap items-center gap-1">
          <span class="shrink-0">from</span>
          <PropertyValueDisplay
            raw={props.action.from}
            all
            definition={props.definition}
            valueLabel={props.valueLabel}
          />
        </span>
      </Show>
      <Show when={sides().to}>
        <span class="flex min-w-0 flex-wrap items-center gap-1">
          <span class="shrink-0">to</span>
          <PropertyValueDisplay
            raw={props.action.to}
            all
            definition={props.definition}
            valueLabel={props.valueLabel}
          />
        </span>
      </Show>
    </>
  );
}

/**
 * One stored property value: select options as the house option pills
 * (system option icon or tag color dot + label), everything else as text.
 * Several options show the `lead` option (else the first) as a pill and a
 * "+N" for the rest, named in its tooltip and for screen readers, so a long
 * multi-select still reads on one line; with `all`, every option shows.
 */
function PropertyValueDisplay(props: {
  raw: unknown;
  lead?: string;
  all?: boolean;
  definition: PropertyDefinitionDomain | undefined;
  valueLabel?: (raw: unknown) => string | undefined;
}) {
  const options = () => {
    const entries = selectOptionEntries(props.raw, props.definition);
    const lead = entries?.find((entry) => entry.id === props.lead);
    return lead && entries
      ? [lead, ...entries.filter((entry) => entry !== lead)]
      : entries;
  };

  return (
    <Show
      when={options()}
      fallback={
        <span class="min-w-0 truncate font-medium text-ink">
          {props.valueLabel?.(props.raw) ??
            propertyValueLabel(props.raw, props.definition)}
        </span>
      }
    >
      {(entries) => (
        <Show
          when={!props.all}
          fallback={
            <For each={entries()}>
              {(entry) => <OptionPill entry={entry} class="max-w-full" />}
            </For>
          }
        >
          <span class="inline-flex min-w-0 items-center gap-1">
            <Show when={entries()[0]} keyed>
              {(first) => <OptionPill entry={first} class="max-w-[20ch]" />}
            </Show>
            <Show when={entries().length > 1}>
              <Tooltip
                as="span"
                class="shrink-0"
                label={entries()
                  .slice(1)
                  .map((entry) => entry.label)
                  .join(', ')}
              >
                <span
                  aria-hidden
                  class="inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-active px-1 text-xxs"
                >
                  +{entries().length - 1}
                </span>
              </Tooltip>
              <span class="sr-only">
                {`, ${entries()
                  .slice(1)
                  .map((entry) => entry.label)
                  .join(', ')}`}
              </span>
            </Show>
          </span>
        </Show>
      )}
    </Show>
  );
}

function OptionPill(props: { entry: SelectOptionEntry; class: string }) {
  return (
    <span
      class={cn(
        'inline-flex min-w-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-ink text-xs leading-tight ring ring-edge-muted/50 ring-inset',
        props.class
      )}
    >
      <PropertyValueIcon optionId={props.entry.id} class="size-3 shrink-0" />
      <Show when={props.entry.color}>
        {(color) => <TagDot color={color()} class="size-2" />}
      </Show>
      <span class="truncate">{props.entry.label}</span>
    </span>
  );
}

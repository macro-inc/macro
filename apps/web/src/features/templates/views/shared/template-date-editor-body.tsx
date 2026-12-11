import { DateSelector } from '@app/components/date-selector/date-selector';
import { t } from '@app/lib/i18n';
import { DatePickerUI } from '@core/component/DatePicker/DatePickerUI';
import { useProperty } from '@property/core/context';
import { useSearchInputFocus } from '@property/utils/focus';
import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import { createMemo, createSignal, Show } from 'solid-js';
import type { TemplateDatePillProps } from '../../components/template-date-pill';
import { fixedTemplateDate, resolveTemplateDates } from '../../core/dates';
import {
  createTemplateDateSearch,
  type TemplateDateAnchor,
  templateDateCompactLabel,
  templateDateResolvedLabel,
  templateDateRuleLabel,
} from '../../primitives/date-search';

export function TemplateDateEditorBody(
  props: TemplateDatePillProps & {
    fillHeight?: boolean;
    /** Focus the search once the hosting menu settles; sheets focus themselves. */
    focusSearch?: boolean;
    selection?: {
      rule: TemplateDate | null;
      onChange(rule: TemplateDate | null): void;
    };
  }
) {
  const context = useProperty();
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const [query, setQuery] = createSignal('');
  const [calendar, setCalendar] = createSignal(false);
  const [input, setInput] = createSignal<HTMLInputElement>();
  // The menu takes focus as it mounts; focus the search once it has settled.
  useSearchInputFocus(input, () => props.focusSearch ?? false);
  const current = () => {
    if (props.selection) return props.selection.rule;
    const rule = props.defaults.dates()?.[props.field];
    if (rule !== undefined) return rule;
    return fixedTemplateDate(
      props.property.value ? new Date(props.property.value) : null,
      timeZone
    );
  };
  const fromStart = () =>
    props.field === 'due' &&
    !props.defaults.dueFromApplyDate &&
    props.defaults.resolved().start;
  const anchor = () => fromStart() || props.defaults.anchor();
  const anchorKind = (): TemplateDateAnchor =>
    fromStart() ? 'start' : 'today';
  const choices = createTemplateDateSearch({
    query,
    anchor,
    anchorKind,
    timeZone,
  });
  const select = (rule: TemplateDate | null) => {
    if (props.selection) props.selection.onChange(rule);
    else props.defaults.setRule(props.field, rule);
  };
  const selected = createMemo(() => {
    const rule = current();
    if (!rule) return undefined;
    return {
      value: rule,
      displayText:
        rule.type === 'relative' && anchorKind() === 'today'
          ? templateDateCompactLabel(rule, 'today')
          : templateDateRuleLabel(rule, anchorKind(), timeZone),
      group:
        rule.type === 'fixed'
          ? t('create.templateFixedDate')
          : t(
              anchorKind() === 'start'
                ? 'create.templateRelativeToStart'
                : 'create.templateRelativeToUseDay'
            ),
      secondaryText:
        rule?.type === 'relative'
          ? templateDateResolvedLabel(rule, anchor(), timeZone)
          : undefined,
    };
  });
  return (
    <DateSelector<TemplateDate>
      options={choices()}
      query={query()}
      onQueryChange={setQuery}
      currentOption={selected()}
      isSameValue={(a, b) =>
        a.type === 'relative' && b.type === 'relative'
          ? a.days === b.days
          : a.type === 'fixed' && b.type === 'fixed' && a.date === b.date
      }
      placeholder={t('create.templateDateSearch')}
      hasClear={Boolean(current())}
      onSelect={select}
      onClear={() => select(null)}
      onCustomDate={() => setCalendar(true)}
      onClose={context.closeEditor}
      closeOnSelect={!props.selection}
      resetOnSearch
      initialIndex={choices().findIndex(({ value }) => {
        const rule = current();
        if (value.type === 'relative' && rule?.type === 'relative')
          return value.days === rule.days;
        if (value.type === 'fixed' && rule?.type === 'fixed')
          return value.date === rule.date;
        return false;
      })}
      labels={{
        customDate: t('taskDates.customDate'),
        calendarHint: t('taskDates.calendarHint'),
        clearDate: t('taskDates.clearDate'),
        empty: t('taskDates.enterDate'),
        noMatches: (query) => t('taskDates.noDatesMatch', { query }),
      }}
      showOptions={!calendar()}
      fillHeight={props.fillHeight}
      inputRef={setInput}
    >
      <Show when={calendar()}>
        <div class="flex min-h-0 justify-center overflow-y-auto text-sm">
          <DatePickerUI
            value={
              resolveTemplateDates(
                { start: current(), due: null },
                anchor(),
                timeZone
              ).start ?? anchor()
            }
            onChange={(date) => {
              select(fixedTemplateDate(date, timeZone));
              if (props.selection) setCalendar(false);
              else context.closeEditor();
            }}
          />
        </div>
      </Show>
    </DateSelector>
  );
}

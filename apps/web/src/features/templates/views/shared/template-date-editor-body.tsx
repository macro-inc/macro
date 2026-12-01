import { t } from '@app/lib/i18n';
import { useProperty } from '@property/core/context';
import { PropertyDateSelector } from '@property/editors/selectors/PropertyDateSelector';
import { Button, Input, Tabs } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { TemplateDatePillProps } from '../../components/template-date-pill';
import {
  fixedTemplateDate,
  resolveTemplateDates,
  templateDayOffset,
} from '../../core/dates';

export function TemplateDateEditorBody(props: TemplateDatePillProps) {
  const context = useProperty();
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const current = () => props.defaults.dates()?.[props.field];
  const [mode, setMode] = createSignal(current()?.type ?? 'fixed');
  const existing = current();
  const [days, setDays] = createSignal(
    existing?.type === 'relative' ? existing.days : 0
  );
  const anchor = () => {
    const snapshot = props.defaults.snapshot();
    const appliedAt = props.defaults.anchor();
    if (props.field === 'start' || props.defaults.dueFromApplyDate)
      return appliedAt;
    const dates = snapshot.dates;
    return dates
      ? (resolveTemplateDates(dates, appliedAt, timeZone).start ?? appliedAt)
      : appliedAt;
  };
  const switchMode = (next: string) => {
    if (next !== 'fixed' && next !== 'relative') return;
    setMode(next);
    if (next === 'relative') {
      const date = props.property.value;
      setDays(date ? templateDayOffset(new Date(date), anchor(), timeZone) : 0);
    }
  };
  const clear = () => {
    props.defaults.setRule(props.field, null);
    context.closeEditor();
  };
  return (
    <div class="flex flex-col gap-2 min-h-0">
      <div class="p-2">
        <Tabs
          aria-label={t('create.templateDateKind')}
          value={mode()}
          onChange={switchMode}
          options={[
            { value: 'fixed', label: t('create.templateFixedDate') },
            { value: 'relative', label: t('create.templateRelativeDate') },
          ]}
        />
      </div>
      <Show
        when={mode() === 'fixed'}
        fallback={
          <div class="flex flex-col gap-3 p-3">
            <label class="flex flex-col gap-2 text-sm">
              {t(
                props.field === 'start'
                  ? 'create.templateDaysAfterToday'
                  : 'create.templateDaysAfterStart'
              )}
              <Input
                type="number"
                min={-3660}
                max={3660}
                step={1}
                value={days()}
                onInput={(event) => setDays(event.currentTarget.valueAsNumber)}
              />
            </label>
            <Button
              size="sm"
              disabled={!Number.isInteger(days()) || Math.abs(days()) > 3660}
              onClick={() => {
                props.defaults.setRule(props.field, {
                  type: 'relative',
                  days: days(),
                });
                context.closeEditor();
              }}
            >
              {t('create.templateApplyDate')}
            </Button>
          </div>
        }
      >
        <PropertyDateSelector
          property={props.property}
          selectedDate={
            props.property.value ? new Date(props.property.value) : null
          }
          onSelectDate={(date) => {
            props.defaults.setRule(
              props.field,
              fixedTemplateDate(date, timeZone)
            );
          }}
          onClose={context.closeEditor}
        />
      </Show>
      <div class="px-2 pb-2">
        <Button variant="ghost" size="sm" fullWidth onClick={clear}>
          {t('create.templateNoDate')}
        </Button>
      </div>
    </div>
  );
}

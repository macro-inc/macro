import { t } from '@app/lib/i18n';
import { Button } from '@ui/components/Button';
import { DatePicker } from '@ui/components/DatePicker';
import { Dialog } from '@ui/components/Dialog';
import { createUniqueId } from 'solid-js';

export type TaskDateRangeDraft = {
  field: 'due' | 'start';
  start: string;
  end: string;
};

const COPY = {
  due: {
    get title() {
      return t('tasksView.dueDateRange');
    },
    get description() {
      return t('tasksView.dueDateRangeDescription');
    },
    get name() {
      return t('viewMenus.dueDate');
    },
  },
  start: {
    get title() {
      return t('tasksView.startDateRange');
    },
    get description() {
      return t('tasksView.startDateRangeDescription');
    },
    get name() {
      return t('viewMenus.startDate');
    },
  },
};

export function TaskDueDateRangeDialog(props: {
  value: TaskDateRangeDraft | undefined;
  onChange(value: TaskDateRangeDraft | undefined): void;
  onApply(): void;
}) {
  const titleId = createUniqueId();
  const copy = () => COPY[props.value?.field ?? 'due'];
  const change = (range: { start: string; end: string }) =>
    props.onChange({ field: props.value?.field ?? 'due', ...range });
  const valid = () =>
    props.value &&
    Boolean(props.value.start || props.value.end) &&
    (!props.value.start ||
      !props.value.end ||
      props.value.start <= props.value.end);
  return (
    <Dialog
      open={!!props.value}
      onOpenChange={(open) => !open && props.onChange(undefined)}
      class="max-w-md"
      position="center"
    >
      <div class="flex flex-col gap-4 p-5">
        <Dialog.Title id={titleId} class="text-base font-medium">
          {copy().title}
        </Dialog.Title>
        <p class="text-sm text-ink-muted">
          {copy().description} {t('tasksView.openEndedRangeHint')}
        </p>
        <div class="grid grid-cols-2 gap-3">
          <label class="flex flex-col gap-1 text-sm">
            {t('viewMenus.from')}
            <DatePicker
              aria-label={t('tasksView.rangeFrom', { name: copy().name })}
              value={props.value?.start ?? ''}
              max={props.value?.end || undefined}
              onChange={(start) =>
                change({ start, end: props.value?.end ?? '' })
              }
            />
          </label>
          <label class="flex flex-col gap-1 text-sm">
            {t('viewMenus.through')}
            <DatePicker
              aria-label={t('tasksView.rangeThrough', { name: copy().name })}
              value={props.value?.end ?? ''}
              min={props.value?.start || undefined}
              onChange={(end) =>
                change({ start: props.value?.start ?? '', end })
              }
            />
          </label>
        </div>
        <div class="flex justify-end gap-2">
          <Button onClick={() => props.onChange(undefined)}>
            {t('common.cancel')}
          </Button>
          <Button variant="accent" disabled={!valid()} onClick={props.onApply}>
            {t('tasksView.apply')}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}

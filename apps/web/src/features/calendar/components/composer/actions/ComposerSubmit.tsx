import { t } from '@app/lib/i18n';
import { sheetActionClasses } from '@components/app/mobile/SheetFooter';
import type { CalendarUpdateScope } from '@service-email/client';
import { Button, Dropdown, Spinner } from '@ui';
import { Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { composerFieldButtonClasses } from '../parts/ComposerFieldRow';

export function ComposerScopeOptions(props: {
  onSelect: (scope: CalendarUpdateScope) => void;
}) {
  return (
    <Dropdown.Group>
      <Dropdown.Item onSelect={() => props.onSelect('this_event')}>
        {t('calendar.applyToThisEvent')}
      </Dropdown.Item>
      <Dropdown.Item onSelect={() => props.onSelect('all')}>
        {t('calendar.applyToAllEvents')}
      </Dropdown.Item>
    </Dropdown.Group>
  );
}
export function ComposerSubmit(
  props: { fullWidth?: boolean; f3?: boolean } = {}
) {
  const model = useCalendarComposer();
  return (
    <Show
      when={!model.calendarFirstSync()}
      fallback={
        <span
          role="status"
          class="text-xs text-ink-muted"
          classList={{ 'block py-2 text-center': props.fullWidth }}
        >
          {t('calendar.syncingCalendar')}
        </span>
      }
    >
      <ComposerSubmitButton {...props} />
    </Show>
  );
}

function ComposerSubmitButton(props: { fullWidth?: boolean; f3?: boolean }) {
  const model = useCalendarComposer();
  const label = () =>
    model.isEdit() ? t('calendar.saveEvent') : t('calendar.createEvent');
  const size = () => (props.fullWidth ? 'lg' : 'md');
  const classes = () =>
    props.fullWidth
      ? sheetActionClasses()
      : props.f3
        ? composerFieldButtonClasses()
        : undefined;
  const disabled = () =>
    model.options.disabled === true ||
    (!model.options.pending && !model.canSave()) ||
    model.conferenceRemovalPending();
  const content = () => (
    <Show when={model.options.pending} fallback={label()}>
      <Spinner size="sm" decorative />
    </Show>
  );
  return (
    <Show
      when={model.options.showRecurringEditNotice}
      fallback={
        <Button
          type="submit"
          form={model.ids.form}
          variant="primary"
          size={size()}
          class={classes()}
          fullWidth={props.fullWidth}
          aria-label={label()}
          disabled={disabled()}
        >
          {content()}
        </Button>
      }
    >
      <Dropdown
        open={model.saveMenuOpen() && !disabled()}
        onOpenChange={model.changeSaveMenuOpen}
        placement="top-end"
      >
        <Dropdown.Trigger
          type="submit"
          form={model.ids.form}
          variant="primary"
          size={size()}
          class={classes()}
          fullWidth={props.fullWidth}
          aria-label={label()}
          disabled={disabled()}
        >
          {content()}
        </Dropdown.Trigger>
        <Dropdown.Content portalScope="local">
          <ComposerScopeOptions onSelect={model.submitWithScope} />
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );
}

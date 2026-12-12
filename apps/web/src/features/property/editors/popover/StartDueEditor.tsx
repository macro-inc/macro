import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { ResultAsync } from 'neverthrow';
import { createSignal, Show } from 'solid-js';
import { useProperty } from '../../core/context';
import type { DateApiValue, DateProperty } from '../../types';
import { isDateProperty } from '../../utils';
import {
  type DateField,
  hasTimeAt,
  type StartDue,
  startDueOf,
} from '../../utils/start-due';
import { propertyDisplayName } from '../../utils/system-labels';
import { StartDueSelector } from '../selectors/StartDueSelector';
import { EditorPopover } from './EditorPopover';

const ENDS: DateField[] = ['start', 'due'];

/**
 * The ends of `from` (each taken from its own source) with the precision each
 * of them has there: timed when either has a time, and then the other one,
 * when set, a whole day.
 */
function endsFrom(from: Record<DateField, StartDue>): StartDue {
  const ends = { start: from.start.start, due: from.due.due };
  const withTime = {
    start: hasTimeAt(from.start, 'start'),
    due: hasTimeAt(from.due, 'due'),
  };
  const timed = withTime.start || withTime.due;
  return {
    ...ends,
    timed,
    wholeDay: timed
      ? ENDS.find((end) => ends[end] && !withTime[end])
      : undefined,
  };
}

export type StartDueEditorProps = {
  /** The date the pill or row that opens the picker shows, and the picker sets. */
  field: DateField;
  /**
   * The other date, a placeholder while it is unset; missing where the entity
   * has no such property, which then never moves.
   */
  other: () => DateProperty | undefined;
  /** Saves the other end, which the pill or row does not own. */
  saveOther: (property: DateProperty, value: DateApiValue) => Promise<unknown>;
};

/** A Start Date or Due Date picker in a popover, opened from its pill or row. */
export function StartDueEditor(props: StartDueEditorProps) {
  const ctx = useProperty();
  return (
    <Show when={ctx.editorOpen() && isDateProperty(ctx.property())}>
      {/* Capped at the room the popper has, so a picker near the screen's edge
          scrolls its list instead of pushing its last rows off. */}
      <EditorPopover class="max-h-[min(28rem,var(--kb-popper-content-available-height,28rem))] *:min-h-0">
        <StartDueEditorBody {...props} />
      </EditorPopover>
    </Show>
  );
}

/**
 * A Start Date or Due Date picker in a `PickerSheet`, titled with the
 * property's name, the sheet a date property uses on touch. A pick saves at
 * once, so Done only closes.
 */
export function StartDueSheetEditor(props: StartDueEditorProps) {
  const ctx = useProperty();
  return (
    <Show when={isDateProperty(ctx.property())}>
      <PickerSheet.Root
        open={ctx.editorOpen()}
        onCancel={ctx.closeEditor}
        focusSearch={false}
      >
        <PickerSheet.Header
          title={propertyDisplayName(ctx.property())}
          onDone={ctx.closeEditor}
        />
        <PickerSheet.Body>
          <StartDueEditorBody {...props} fillHeight focusSearch={false} />
        </PickerSheet.Body>
      </PickerSheet.Root>
    </Show>
  );
}

/**
 * A Start Date or Due Date picker: a popover on desktop, and on touch the
 * sheet titled with the property's name that date properties open there.
 */
export function StartDueDateEditor(props: StartDueEditorProps) {
  return (
    <Show when={isTouchDevice()} fallback={<StartDueEditor {...props} />}>
      <StartDueSheetEditor {...props} />
    </Show>
  );
}

function StartDueEditorBody(
  props: StartDueEditorProps & { fillHeight?: boolean; focusSearch?: boolean }
) {
  const ctx = useProperty();
  const own = ctx.property() as DateProperty;
  const other = props.other();
  const end = (field: DateField) => (field === props.field ? own : other);
  const [dates, setDates] = createSignal<StartDue>(
    startDueOf(end('start'), end('due'))
  );

  const save = async (field: DateField, next: StartDue) => {
    const value: DateApiValue = {
      valueType: 'DATE',
      value: next[field],
      ...(hasTimeAt(next, field) ? { hasTime: true } : {}),
    };
    if (field === props.field) {
      await ctx.onSave?.(own, value);
      return;
    }
    if (other) await props.saveOther(other, value);
  };

  // What the server holds, so a failed save shows the persisted ends again.
  let saved: StartDue = dates();
  // How many edits each end has had, so a failed save never undoes a newer one.
  const edits: Record<DateField, number> = { start: 0, due: 0 };
  // Saves run in the order they were made, so an older one never lands last.
  let pending: Promise<void> = Promise.resolve();

  // The server keeps a start on or before the saved due date, so a start
  // moving past that due date waits until the new due date is saved.
  // What the server holds once `field` of `next` is saved: each end keeps
  // the precision it was last saved with.
  const savedWith = (field: DateField, next: StartDue): StartDue =>
    endsFrom({
      start: field === 'start' ? next : saved,
      due: field === 'due' ? next : saved,
    });

  const saveOrder = (next: StartDue, changed: DateField[]): DateField[] =>
    changed.includes('due') && next.start && saved.due && next.start > saved.due
      ? ['due', ...changed.filter((end) => end !== 'due')]
      : changed;

  const commit = async (
    next: StartDue,
    ends: DateField[],
    made: Record<DateField, number>
  ) => {
    const changed = saveOrder(next, ends);
    for (const [index, field] of changed.entries()) {
      const result = await ResultAsync.fromPromise(
        save(field, next),
        (error) => error
      );
      if (result.isOk()) {
        saved = savedWith(field, next);
        continue;
      }
      // mutation onError owns toast
      const restore = changed
        .slice(index)
        .filter((end) => edits[end] === made[end]);
      // Only a restored end takes back its saved value and precision; the
      // other end keeps what is shown, with the precision it has there.
      setDates((shown) =>
        endsFrom({
          start: restore.includes('start') ? saved : shown,
          due: restore.includes('due') ? saved : shown,
        })
      );
      return;
    }
  };

  const enqueue = (next: StartDue, changed: DateField[]) => {
    for (const end of changed) edits[end] += 1;
    const made = { ...edits };
    const previous = pending;
    pending = (async () => {
      await previous;
      await commit(next, changed, made);
    })();
    return pending;
  };

  return (
    <StartDueSelector
      dates={dates()}
      field={props.field}
      onChange={(next, changed) => {
        // The picks say which end is a whole day: Add time and a picked time
        // give a date one, and every other pick keeps what each date had.
        setDates(next);
        fireAndForget(enqueue(next, changed), 'property-editor');
      }}
      onClose={() => ctx.closeEditor()}
      fillHeight={props.fillHeight}
      focusSearch={props.focusSearch}
    />
  );
}

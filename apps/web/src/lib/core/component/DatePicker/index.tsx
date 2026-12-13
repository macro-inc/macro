import { floatWithElement } from '@core/component/LexicalMarkdown/directive/floatWithElement';
import clickOutside from '@core/directive/clickOutside';
import { Calendar } from '@ui';

false && floatWithElement;
false && clickOutside;

type DatePickerProps = {
  value: Date;
  onChange: (date: Date) => void;
  onClose: () => void;
  anchorRef: HTMLElement;
};

/** A calendar floating under `anchorRef`, on the app's menu surface. */
export function DatePicker(props: DatePickerProps) {
  // The calendar's month menu renders in a portal; a press there stays inside.
  const closeUnlessInMenu = (e: PointerEvent | MouseEvent) => {
    if (e.target instanceof Element && e.target.closest('[role="menu"]'))
      return;
    props.onClose();
  };
  return (
    <div
      class="menu-surface z-action-menu w-64 p-3"
      use:floatWithElement={{ element: () => props.anchorRef, spacing: 6 }}
      use:clickOutside={closeUnlessInMenu}
    >
      <Calendar
        value={props.value}
        required
        fixedWeeks
        onValueChange={(date) => date && props.onChange(date)}
      />
    </div>
  );
}

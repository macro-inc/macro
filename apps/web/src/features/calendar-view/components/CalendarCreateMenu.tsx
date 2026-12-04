import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { t } from '@app/lib/i18n';
import { Dropdown } from '@ui';
import type { JSX } from 'solid-js';

/** Menu presentation; consumers supply creation actions. */
export function CalendarCreateMenu(props: {
  children: JSX.Element;
  presentation: 'sidebar' | 'toolbar';
  restoreFocus?: boolean;
  iconOnly?: boolean;
}) {
  return (
    <Dropdown
      modal={false}
      placement={
        props.presentation === 'toolbar' ? 'bottom-end' : 'bottom-start'
      }
    >
      <Dropdown.Trigger
        as={ViewCreateButton}
        presentation={props.presentation}
        iconOnly={props.iconOnly}
        menu
        aria-label={t('calendar.createMenu')}
      />
      <Dropdown.Content
        class="w-80 max-w-[calc(100vw-2rem)]"
        onPointerDownOutside={closeMenuWithoutCreatingEvent}
        onCloseAutoFocus={(event) => {
          if (props.restoreFocus === false) event.preventDefault();
        }}
      >
        <Dropdown.Group>{props.children}</Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

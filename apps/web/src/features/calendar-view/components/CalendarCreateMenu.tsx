import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { t } from '@app/lib/i18n';
import { Dropdown } from '@ui';
import { createContext, type JSX, useContext } from 'solid-js';

const CalendarCreateMenuTriggerContext =
  createContext<() => HTMLElement | undefined>();

/** Resolves the New button that opened the enclosing create menu. */
export function useCalendarCreateMenuTrigger() {
  return useContext(CalendarCreateMenuTriggerContext);
}

/** Menu presentation; consumers supply creation actions. */
export function CalendarCreateMenu(props: {
  children: JSX.Element;
  presentation: 'sidebar' | 'toolbar';
  restoreFocus?: boolean;
  iconOnly?: boolean;
}) {
  const composerHost = useCalendarComposerHost();
  let trigger: HTMLButtonElement | undefined;
  const resolveTrigger = () => {
    if (trigger?.isConnected) return trigger;
    // Pinning the composer unmounts the sidebar until close; look up the
    // remounted trigger by presentation when the original button left the DOM.
    return (
      composerHost
        ?.boundary()
        ?.querySelector<HTMLElement>(
          `[data-calendar-create-menu="${props.presentation}"]`
        ) ?? undefined
    );
  };

  return (
    <CalendarCreateMenuTriggerContext.Provider value={resolveTrigger}>
      <Dropdown
        modal={false}
        placement={
          props.presentation === 'toolbar' ? 'bottom-end' : 'bottom-start'
        }
      >
        <Dropdown.Trigger
          ref={(element: HTMLButtonElement) => {
            trigger = element;
          }}
          as={ViewCreateButton}
          presentation={props.presentation}
          iconOnly={props.iconOnly}
          menu
          data-calendar-create-menu={props.presentation}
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
    </CalendarCreateMenuTriggerContext.Provider>
  );
}

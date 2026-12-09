import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { canEditCalendarEvent } from '@app/features/calendar/utils/event-interaction';
import { type ComponentProps, Show } from 'solid-js';
import { SelectedEventDetails } from '../components/SelectedEventDetails';

type SelectedCalendarEventProps = ComponentProps<typeof SelectedEventDetails>;

/** An editor owns its editable occurrence; other selections retain the existing detail surface. */
export function SelectedCalendarEvent(props: SelectedCalendarEventProps) {
  const host = useCalendarComposerHost();
  return (
    <Show when={props.event() && props.selection()} keyed>
      {(selection) => {
        const event = () =>
          props.selection() === selection ? props.event() : undefined;
        const shownInComposer = () => {
          const shown = event();
          if (!shown || !canEditCalendarEvent(shown)) return false;
          return host?.sessions.state.session?.request.event?.id === shown.id;
        };
        return (
          <Show when={!shownInComposer()}>
            <SelectedEventDetails
              {...props}
              event={event}
              onClose={() => {
                // Closing a replaced overlay must not clear a newer occurrence selection.
                if (host?.sessions.state.transitioning) return;
                if (props.selection() === selection) props.onClose();
              }}
            />
          </Show>
        );
      }}
    </Show>
  );
}

import { Show } from 'solid-js';
import { MobileCallEditor } from '../../../components/call/CallEditor';
import { useCalendarComposer } from '../../../context/calendar-composer-context';

/** The sheet's call row: the row's button holds its mark, edge to edge. */
export function MobileComposerConference() {
  const model = useCalendarComposer();
  const existing = () => {
    const kind = model.controller.initialConferenceChoice();
    const conference = model.existingConference();
    if (kind === 'none' || !conference) return undefined;
    return { kind, url: conference.url };
  };
  return (
    <Show when={model.showsConference()}>
      <MobileCallEditor
        provider={model.capabilities()?.conferenceProvider}
        macroEnabled={model.macroCallsEnabled()}
        value={model.state().conference}
        original={model.controller.initialConferenceChoice()}
        keepOrRemoveOnly={model.conferenceLocked()}
        hasChoice={model.controller.conferenceHasChoice()}
        existing={existing()}
        readOnly={!model.conferenceEditable()}
        join={model.existingConference()}
        disabled={model.fieldIsDisabled('conference')}
        onChange={(choice) => model.controller.setField('conference', choice)}
      />
    </Show>
  );
}

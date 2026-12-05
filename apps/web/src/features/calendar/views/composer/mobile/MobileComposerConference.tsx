import { MobileCallEditor } from '../../../components/call/CallEditor';
import { useCalendarComposer } from '../../../context/calendar-composer-context';

export function MobileComposerConference() {
  const model = useCalendarComposer();
  const existing = () => {
    const kind = model.controller.initialConferenceChoice();
    const conference = model.existingConference();
    if (kind === 'none' || !conference) return undefined;
    return { kind, url: conference.url };
  };
  return (
    <MobileCallEditor
      provider={model.capabilities()?.conferenceProvider}
      macroEnabled={model.macroCallsEnabled()}
      value={model.state().conference}
      original={model.controller.initialConferenceChoice()}
      hasChoice={model.controller.conferenceHasChoice()}
      existing={existing()}
      disabled={model.fieldIsDisabled('conference')}
      onChange={(choice) => model.controller.setField('conference', choice)}
    />
  );
}

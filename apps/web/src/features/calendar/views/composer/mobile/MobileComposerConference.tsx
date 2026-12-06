import { SheetRow } from '@components/app/mobile/SheetRow';
import { CallMark } from '../../../components/call/CalendarCallPresentation';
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
  const kind = () => model.state().conference;
  return (
    <SheetRow
      icon={
        // On the first line: the row's 6px inset plus its 22px line.
        <span class="flex h-[34px] items-center">
          <CallMark kind={kind() === 'none' ? undefined : kind()} />
        </span>
      }
      class="items-start"
    >
      <MobileCallEditor
        provider={model.capabilities()?.conferenceProvider}
        macroEnabled={model.macroCallsEnabled()}
        value={model.state().conference}
        original={model.controller.initialConferenceChoice()}
        keepOrRemoveOnly={model.conferenceLocked()}
        hasChoice={model.controller.conferenceHasChoice()}
        existing={existing()}
        disabled={model.fieldIsDisabled('conference')}
        onChange={(choice) => model.controller.setField('conference', choice)}
      />
    </SheetRow>
  );
}

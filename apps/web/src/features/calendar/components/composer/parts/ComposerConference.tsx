import type { CalendarCallChoice } from '../../../core/calendar-call';
import { DesktopCallEditor } from '../../call/CallEditor';

export interface ComposerConferenceProps {
  provider?: 'google_meet' | 'microsoft_teams' | 'other' | null;
  macroEnabled: boolean;
  value: CalendarCallChoice;
  hasChoice?: boolean;
  original: CalendarCallChoice;
  keepOrRemoveOnly?: boolean;
  existing?: {
    url: string;
    start?: string;
    end?: string;
    accountEmail?: string;
  };
  onChange: (value: CalendarCallChoice) => void;
  disabled?: boolean;
  wide?: boolean;
  defaultOpen?: boolean;
  readOnly?: boolean;
}

export function ComposerConference(props: ComposerConferenceProps) {
  const existing = () =>
    props.original !== 'none' && props.existing
      ? { kind: props.original, url: props.existing.url }
      : undefined;
  return (
    <DesktopCallEditor
      provider={props.provider}
      macroEnabled={props.macroEnabled}
      value={props.value}
      hasChoice={props.hasChoice}
      original={props.original}
      keepOrRemoveOnly={props.keepOrRemoveOnly}
      existing={existing()}
      disabled={props.disabled}
      onChange={props.onChange}
      wide={props.wide}
      defaultOpen={props.defaultOpen}
      readOnly={props.readOnly}
      join={props.existing}
    />
  );
}

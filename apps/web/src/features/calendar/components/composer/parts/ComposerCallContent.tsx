import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';
import { openExternalUrl } from '@core/util/url';
import googleMeetLogo from '@icon/google-meet-color.svg?url';
import MacroLogo from '@icon/macro-logo.svg';
import microsoftTeamsLogo from '@icon/microsoft-teams-color.svg?url';
import CopyIcon from '@icon/system/regular/copy.svg';
import CameraIcon from '@icon/system/regular/video-camera.svg';
import NoCameraIcon from '@icon/system/regular/video-camera-slash.svg';
import zoomLogo from '@icon/zoom-color.svg?url';
import { Button, CopyButton, Tooltip } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import {
  conferenceJoinUrl,
  keptConferenceName,
} from '../../../utils/conference-link';
import type { EventEditorConferenceChoice } from '../event-form-model';

export const CONFERENCE_STUBS: Partial<
  Record<EventEditorConferenceChoice, string>
> = {
  macro: 'macro.com/meet/…',
  google_meet: 'meet.google.com/…',
  microsoft_teams: 'teams.microsoft.com/…',
};

export function ComposerCallIcon(props: {
  choice: EventEditorConferenceChoice;
  url?: string;
  empty?: boolean;
  mobile?: boolean;
}) {
  const kind = () =>
    props.choice === 'existing'
      ? keptConferenceName(props.url ?? '')
      : props.choice;
  return (
    <span
      aria-hidden="true"
      class="flex w-5 shrink-0 items-center justify-center text-ink-muted"
      classList={{ 'h-8': !props.mobile, 'h-[22px]': props.mobile }}
    >
      <Switch fallback={<CameraIcon class="size-[18px]" />}>
        <Match when={kind() === 'macro'}>
          <MacroLogo class="size-[18px]" />
        </Match>
        <Match when={kind() === 'google_meet' || kind() === 'Google Meet'}>
          <img src={googleMeetLogo} alt="" class="size-[18px]" />
        </Match>
        <Match
          when={kind() === 'microsoft_teams' || kind() === 'Microsoft Teams'}
        >
          <img src={microsoftTeamsLogo} alt="" class="size-[18px]" />
        </Match>
        <Match when={kind() === 'Zoom'}>
          <img src={zoomLogo} alt="" class="size-[18px]" />
        </Match>
        <Match when={kind() === 'none' && !props.empty}>
          <NoCameraIcon class="size-[18px]" />
        </Match>
      </Switch>
    </span>
  );
}

export function ComposerCallText(props: {
  title: string;
  detail?: string;
  placeholder?: boolean;
  empty?: boolean;
}) {
  let titleElement: HTMLSpanElement | undefined;
  let detailElement: HTMLSpanElement | undefined;
  return (
    <Tooltip
      as="span"
      class="min-w-0 flex-1 flex-col items-stretch text-left"
      label={[props.title, props.detail].filter(Boolean).join('\n')}
      measureTarget={() =>
        titleElement && titleElement.scrollWidth > titleElement.clientWidth
          ? titleElement
          : detailElement
      }
    >
      <span
        ref={titleElement}
        class="block truncate text-base leading-[22px]"
        classList={{ 'text-ink-subtle': props.empty, 'text-ink': !props.empty }}
      >
        {props.title}
      </span>
      <Show when={props.detail}>
        {(detail) => (
          <span
            ref={detailElement}
            class="block truncate text-sm leading-5"
            classList={{
              'text-ink-subtle': props.placeholder,
              'text-ink-muted': !props.placeholder,
            }}
          >
            {detail()}
          </span>
        )}
      </Show>
    </Tooltip>
  );
}

export function ComposerCallActions(props: {
  url: string;
  accountEmail?: string;
}) {
  return (
    <span class="flex shrink-0 items-center gap-1 self-center">
      <CopyButton
        aria-label={t('calendar.copyCallLink')}
        tooltip={t('calendar.copyCallLink')}
        variant="ghost"
        size="icon-sm"
        icon={<CopyIcon class="size-4" />}
        onClick={async (event) => {
          event.stopPropagation();
          if (await writeClipboardData({ 'text/plain': props.url }))
            return true;
          toast.failure(t('calendar.copyCallLinkFailed'));
          return false;
        }}
      />
      <Button
        variant="secondary"
        finish="flat"
        size="sm"
        aria-label={t('calendar.joinMeeting')}
        onClick={(event) => {
          event.stopPropagation();
          openExternalUrl(conferenceJoinUrl(props.url, props.accountEmail));
        }}
      >
        {t('calendar.join')}
      </Button>
    </span>
  );
}

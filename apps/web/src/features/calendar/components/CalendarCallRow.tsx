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
import { mergeRefs } from '@solid-primitives/refs';
import { Button, CopyButton, Tooltip } from '@ui';
import { type ComponentProps, Match, Show, Switch, splitProps } from 'solid-js';
import {
  conferenceJoinUrl,
  keptConferenceName,
} from '../utils/conference-link';
import type { EventEditorConferenceChoice } from './composer/event-form-model';

export const CONFERENCE_STUBS: Partial<
  Record<EventEditorConferenceChoice, string>
> = {
  macro: 'macro.com/meet/…',
  google_meet: 'meet.google.com/…',
  microsoft_teams: 'teams.microsoft.com/…',
};

function CallIcon(props: {
  choice: EventEditorConferenceChoice;
  url?: string;
  empty?: boolean;
  mobile?: boolean;
  viewing?: boolean;
}) {
  const kind = () =>
    props.choice === 'existing'
      ? keptConferenceName(props.url ?? '')
      : props.choice;
  return (
    <span
      aria-hidden="true"
      class="flex shrink-0 items-center justify-center text-ink-muted"
      classList={{
        'h-8': !props.mobile,
        'h-[22px]': props.mobile,
        'w-6': props.viewing,
        'w-5': !props.viewing,
      }}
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

function CallText(props: {
  title: string;
  detail?: string;
  placeholder?: boolean;
  empty?: boolean;
}) {
  return (
    <span class="min-w-0 flex-1 text-left">
      <span
        data-call-text
        class="block truncate text-base leading-[22px]"
        classList={{ 'text-ink-subtle': props.empty, 'text-ink': !props.empty }}
      >
        {props.title}
      </span>
      <Show when={props.detail}>
        {(detail) => (
          <span
            data-call-text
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
    </span>
  );
}

/** The real button owns hover and focus, including its extended row hit area. */
function CallButton(props: ComponentProps<'button'> & { hint: string }) {
  const [local, rest] = splitProps(props, ['hint', 'ref', 'children']);
  let button: HTMLButtonElement | undefined;
  return (
    <Tooltip.Root
      measureTarget={() =>
        Array.from(
          button?.querySelectorAll<HTMLElement>('[data-call-text]') ?? []
        ).find((element) => element.scrollWidth > element.clientWidth)
      }
    >
      <Tooltip.Trigger
        as="button"
        {...rest}
        ref={mergeRefs((element: HTMLButtonElement) => {
          button = element;
        }, local.ref)}
      >
        {local.children}
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>{local.hint}</Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

function CallCopy(props: { url: string }) {
  return (
    <CopyButton
      aria-label={t('calendar.copyCallLink')}
      tooltip={t('calendar.copyCallLink')}
      variant="ghost"
      size="icon-sm"
      icon={<CopyIcon class="size-4" />}
      onClick={async (event) => {
        event.stopPropagation();
        if (await writeClipboardData({ 'text/plain': props.url })) return true;
        toast.failure(t('calendar.copyCallLinkFailed'));
        return false;
      }}
    />
  );
}

/** One provider row for editing and viewing; the host owns selection and placement. */
export function CalendarCallRow(props: {
  mode: 'edit' | 'view';
  choice: EventEditorConferenceChoice;
  title: string;
  detail?: string;
  url?: string;
  accountEmail?: string;
  placeholder?: boolean;
  empty?: boolean;
  mobile?: boolean;
  buttonProps?: ComponentProps<'button'>;
  choiceMarker?: boolean;
}) {
  const noLinkChoice = () =>
    props.mode === 'edit' && props.choice === 'none' && !props.detail;
  const content = () => (
    <span
      class="flex min-w-0 flex-1"
      classList={{
        'items-start': !noLinkChoice(),
        'items-center': noLinkChoice(),
        'gap-2.5': props.mode === 'view',
        'gap-3': props.mode === 'edit',
      }}
    >
      <CallIcon
        choice={props.choice}
        url={props.url}
        empty={props.empty}
        mobile={props.mobile}
        viewing={props.mode === 'view'}
      />
      <span
        class="flex min-w-0 flex-1 items-center"
        classList={{
          'py-1': !props.mobile,
          'min-h-8': !props.mobile && !noLinkChoice(),
          'min-h-[50px]': !props.mobile && noLinkChoice(),
          'min-h-[42px]': props.mobile && noLinkChoice(),
          'pl-3': !props.mobile && props.mode === 'edit',
          'pr-1.5': !props.mobile && !!props.url,
          'pr-2.5': !props.mobile && !props.url,
        }}
      >
        <CallText
          title={props.title}
          detail={props.detail}
          placeholder={props.placeholder}
          empty={props.empty}
        />
      </span>
    </span>
  );
  let passive: HTMLDivElement | undefined;
  return (
    <div class="flex min-w-0 flex-1 items-center gap-1">
      <Show
        when={props.buttonProps}
        fallback={
          <Tooltip
            class="min-w-0 flex-1"
            tabIndex={0}
            label={[props.title, props.detail].filter(Boolean).join('\n')}
            measureTarget={() =>
              Array.from(
                passive?.querySelectorAll<HTMLElement>('[data-call-text]') ?? []
              ).find((element) => element.scrollWidth > element.clientWidth)
            }
          >
            <div ref={passive} class="min-w-0 flex-1">
              {content()}
            </div>
          </Tooltip>
        }
      >
        {(button) => (
          <CallButton
            {...button()}
            data-call-choice={props.choiceMarker ? '' : undefined}
            hint={[props.title, props.detail].filter(Boolean).join('\n')}
          >
            {content()}
          </CallButton>
        )}
      </Show>
      <Show when={props.url}>
        {(url) => (
          <span class="relative flex shrink-0 items-center gap-1 self-center">
            <CallCopy url={url()} />
            <Show when={props.mode === 'view'}>
              <Button
                variant="secondary"
                finish="flat"
                size="sm"
                aria-label={t('calendar.joinMeeting')}
                onClick={(event) => {
                  event.stopPropagation();
                  openExternalUrl(conferenceJoinUrl(url(), props.accountEmail));
                }}
              >
                {t('calendar.join')}
              </Button>
            </Show>
          </span>
        )}
      </Show>
    </div>
  );
}

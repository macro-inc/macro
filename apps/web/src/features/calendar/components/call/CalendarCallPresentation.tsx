import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { writeClipboardData } from '@core/util/dataTransfer';
import { openExternalUrl } from '@core/util/url';
import googleMeetLogo from '@icon/google-meet-color.svg?url';
import MacroLogo from '@icon/macro-logo.svg';
import microsoftTeamsLogo from '@icon/microsoft-teams-color.svg?url';
import CopyIcon from '@icon/system/regular/copy.svg';
import CameraIcon from '@icon/system/regular/video-camera.svg';
import NoCameraIcon from '@icon/system/regular/video-camera-slash.svg';
import { Button, CopyButton } from '@ui';
import {
  createEffect,
  createSignal,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import {
  type CalendarCall,
  type CalendarCallChoice,
  type CalendarCallKind,
  calendarCallIsUpcoming,
  calendarCallNextCheck,
} from '../../core/calendar-call';
import { conferenceJoinUrl } from '../../utils/conference-link';

const STUBS: Record<CalendarCallKind, string> = {
  macro: 'macro.com/meet/…',
  google_meet: 'meet.google.com/…',
  microsoft_teams: 'teams.microsoft.com/…',
};

export function callName(kind: CalendarCallKind): string {
  if (kind === 'macro') return t('calendar.macroCall');
  if (kind === 'google_meet') return 'Google Meet';
  return 'Microsoft Teams';
}

export function CallMark(props: { kind?: CalendarCallChoice }) {
  return (
    <span
      class="grid size-5 shrink-0 place-items-center text-ink-muted"
      aria-hidden="true"
    >
      <Switch fallback={<CameraIcon class="size-[18px]" />}>
        <Match when={props.kind === 'macro'}>
          <MacroLogo class="size-[18px]" />
        </Match>
        <Match when={props.kind === 'google_meet'}>
          <img src={googleMeetLogo} alt="" class="size-[18px]" />
        </Match>
        <Match when={props.kind === 'microsoft_teams'}>
          <img src={microsoftTeamsLogo} alt="" class="size-[18px]" />
        </Match>
        <Match when={props.kind === 'none'}>
          <NoCameraIcon class="size-[18px]" />
        </Match>
      </Switch>
    </span>
  );
}

export function joinCalendarCall(call: CalendarCall, accountEmail?: string) {
  const interaction = beginInteraction('calendar.call.join', {
    attributes: { 'calendar.call.kind': call.kind },
  });
  try {
    openExternalUrl(conferenceJoinUrl(call.url, accountEmail), {
      skipInterceptors: true,
    });
  } finally {
    interaction.end();
  }
}

export function CalendarCallSummary(props: {
  choice: CalendarCallChoice;
  call?: CalendarCall;
  editable?: boolean;
  mobile?: boolean;
  start?: string;
  end?: string;
  accountEmail?: string;
  disabled?: boolean;
  expanded?: boolean;
  triggerRef?: (button: HTMLButtonElement) => void;
  onOpen?: () => void;
  renderTrigger?: (
    content: JSX.Element,
    className: string,
    label: string
  ) => JSX.Element;
}) {
  const [now, setNow] = createSignal(Date.now());
  createEffect(() => {
    const current = now();
    if (!props.start || !props.end || props.editable) return;
    const delay = calendarCallNextCheck(props.start, props.end, current);
    if (delay === undefined) return;
    const timer = setTimeout(() => setNow(Date.now()), delay);
    onCleanup(() => clearTimeout(timer));
  });
  const actualCall = () =>
    props.call?.kind === props.choice ? props.call : undefined;
  const title = () =>
    props.choice === 'none'
      ? t('calendar.addMeetingLink')
      : callName(props.choice);
  const detail = () =>
    props.choice === 'none'
      ? undefined
      : (actualCall()?.url.replace(/^https?:\/\//, '') ?? STUBS[props.choice]);
  const content = () => (
    <span class="pointer-events-none relative block min-w-0">
      <span
        class="block truncate text-sm leading-5"
        classList={{ 'text-ink-extra-muted': props.choice === 'none' }}
      >
        {title()}
      </span>
      <Show when={detail()}>
        {(value) => (
          <span
            class="block truncate text-xs leading-4"
            classList={{
              'text-ink-extra-muted': !actualCall(),
              'text-ink-muted': !!actualCall(),
            }}
          >
            {value()}
          </span>
        )}
      </Show>
    </span>
  );
  return (
    <div class="flex min-w-0 items-start gap-3">
      <span class="grid h-8 w-5 shrink-0 place-items-center">
        <CallMark kind={props.choice === 'none' ? undefined : props.choice} />
      </span>
      <div class="relative isolate flex min-w-0 flex-1 items-center rounded-lg not-touch:hover:bg-ink/6">
        <Show
          when={props.renderTrigger}
          fallback={
            <button
              ref={props.triggerRef}
              type="button"
              class="min-w-0 flex-1 rounded-lg px-3 py-1 text-left before:absolute before:inset-y-0 before:-left-8 before:right-0 before:rounded-lg before:content-[''] keyboard:focus-visible:outline-none keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
              disabled={props.disabled}
              aria-label={
                props.editable
                  ? `${t('calendar.conferencing')}: ${title()}`
                  : t('calendar.joinMeeting')
              }
              aria-expanded={props.editable ? props.expanded : undefined}
              onClick={() => {
                if (props.editable) props.onOpen?.();
                else {
                  const call = actualCall();
                  if (call) joinCalendarCall(call, props.accountEmail);
                }
              }}
            >
              {content()}
            </button>
          }
        >
          {(renderTrigger) =>
            renderTrigger()(
              content(),
              "min-w-0 flex-1 rounded-lg px-3 py-1 text-left before:absolute before:inset-y-0 before:-left-8 before:right-0 before:rounded-lg before:content-[''] keyboard:focus-visible:outline-none keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted",
              `${t('calendar.conferencing')}: ${title()}`
            )
          }
        </Show>
        <Show when={actualCall()}>
          {(call) => (
            <div class="relative z-10 flex shrink-0 items-center gap-1 pr-1">
              <CopyButton
                aria-label={t('calendar.copyCallLink')}
                tooltip={t('calendar.copyCallLink')}
                copiedTooltip={t('common.copied')}
                variant="ghost"
                size="icon-sm"
                icon={<CopyIcon class="size-4" />}
                onClick={async (event) => {
                  event.stopPropagation();
                  return writeClipboardData({ 'text/plain': call().url });
                }}
              />
              <Show when={!props.editable}>
                <Button
                  variant={
                    props.start &&
                    props.end &&
                    calendarCallIsUpcoming(props.start, props.end, now())
                      ? 'primary'
                      : 'secondary'
                  }
                  size="sm"
                  aria-label={t('calendar.joinMeeting')}
                  onClick={() => joinCalendarCall(call(), props.accountEmail)}
                >
                  {t('calendar.join')}
                </Button>
              </Show>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}

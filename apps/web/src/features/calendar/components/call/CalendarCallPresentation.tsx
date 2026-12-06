import { formatLocale, t } from '@app/lib/i18n';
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

/**
 * A choice as its row shows it once chosen: the name, then the link (or its
 * stub before the link exists). With no link, the row names the calls it can
 * add under "Add meeting link"; the menu's "No meeting link" is one line,
 * centred at the two-line choices' height.
 */
export function CallChoiceLines(props: {
  choice: CalendarCallChoice;
  call?: CalendarCall;
  /** The name line for "none": "Add meeting link" on the row. */
  noneLabel: string;
  /** The calls this event can have: on the row, under "Add meeting link". */
  available?: readonly CalendarCallKind[];
}) {
  const actual = () =>
    props.call?.kind === props.choice ? props.call : undefined;
  const detail = () =>
    props.choice === 'none'
      ? undefined
      : (actual()?.url.replace(/^https?:\/\//, '') ?? STUBS[props.choice]);
  const availableNames = () =>
    props.available?.length
      ? new Intl.ListFormat(formatLocale(), {
          type: 'unit',
          style: 'short',
        }).format(props.available.map(callName))
      : undefined;
  return (
    <Show
      when={props.choice !== 'none' || availableNames()}
      fallback={
        // One line, centred where two-line choices put their two.
        <span class="flex min-h-9 min-w-0 flex-1 items-center text-left">
          <span class="block truncate text-ink-extra-muted">
            {props.noneLabel}
          </span>
        </span>
      }
    >
      <span class="block min-w-0 flex-1 text-left">
        <span
          class="block truncate"
          classList={{ 'text-ink-extra-muted': props.choice === 'none' }}
        >
          {props.choice === 'none' ? props.noneLabel : callName(props.choice)}
        </span>
        <Show
          when={props.choice !== 'none'}
          fallback={
            <span class="block truncate text-xs text-ink-muted">
              {availableNames()}
            </span>
          }
        >
          <span
            class="block truncate text-xs"
            classList={{
              'text-ink-extra-muted': !actual(),
              'text-ink-muted': !!actual(),
            }}
            // A stub only hints at the link to come: screen readers skip it.
            aria-hidden={actual() ? undefined : 'true'}
          >
            {detail()}
          </span>
        </Show>
      </span>
    </Show>
  );
}

function callName(kind: CalendarCallKind): string {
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
  /** The calls an editable row offers, listed while it has none. */
  available?: readonly CalendarCallKind[];
  editable?: boolean;
  /** Off where the surrounding layout draws the mark in its own column. */
  showMark?: boolean;
  start?: string;
  end?: string;
  accountEmail?: string;
  disabled?: boolean;
  expanded?: boolean;
  triggerRef?: (button: HTMLButtonElement) => void;
  onOpen?: () => void;
  /** Renders the row as another control's trigger, such as a menu's. */
  trigger?: (content: JSX.Element, label: () => string) => JSX.Element;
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
  const label = () =>
    props.editable
      ? `${t('calendar.conferencing')}: ${title()}`
      : t('calendar.joinMeeting');
  // The row's actions lie over its end, so the text stops short of them.
  const content = () => (
    <span
      class="block w-full min-w-0"
      classList={{
        'pr-8': !!actualCall() && props.editable,
        'pr-24': !!actualCall() && !props.editable,
      }}
    >
      <CallChoiceLines
        choice={props.choice}
        call={props.call}
        noneLabel={t('calendar.addMeetingLink')}
        available={props.available}
      />
    </span>
  );
  return (
    <div class="flex min-w-0 items-start gap-3">
      <Show when={props.showMark !== false}>
        <span class="grid h-9 w-5 shrink-0 place-items-center">
          <CallMark kind={props.choice === 'none' ? undefined : props.choice} />
        </span>
      </Show>
      <div class="relative min-w-0 flex-1">
        <Show
          when={props.trigger}
          fallback={
            <Button
              ref={props.triggerRef}
              variant="row"
              size="summary"
              fullWidth
              disabled={props.disabled}
              aria-label={label()}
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
            </Button>
          }
        >
          {(trigger) => trigger()(content(), label)}
        </Show>
        <Show when={actualCall()}>
          {(call) => (
            <div class="absolute inset-y-0 right-1 flex items-center gap-1">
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

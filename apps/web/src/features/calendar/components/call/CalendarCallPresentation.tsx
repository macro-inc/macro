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
import { Button, CopyButton, cn } from '@ui';
import {
  createEffect,
  createSignal,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  CALENDAR_CALL_LINK_STUBS,
  type CalendarCall,
  type CalendarCallChoice,
  type CalendarCallKind,
  calendarCallIsUpcoming,
  calendarCallNextCheck,
} from '../../core/calendar-call';
import { conferenceJoinUrl } from '../../utils/conference-link';
import { composerSelectTriggerClasses } from '../composer/parts/ComposerFieldRow';
import { useComposerRowTwoLines } from '../composer/rows/ComposerRow';

/**
 * The one call an empty row adds directly, when the event's calendar offers
 * exactly one; with more, the row opens a menu of them.
 */
export function soleCalendarCall(
  available: readonly CalendarCallKind[] | undefined
): CalendarCallKind | undefined {
  return available?.length === 1 ? available[0] : undefined;
}

/**
 * A choice as its row shows it once chosen: the name, then the link (or its
 * stub before the link exists). With no link, the row offers the calls it can
 * add: the one call by name over its stub, or "Add meeting link" over their
 * names. The menu's "No meeting link" is one line, centred at the two-line
 * choices' height.
 */
export function CallChoiceLines(props: {
  choice: CalendarCallChoice;
  call?: CalendarCall;
  /** The name line for "none": "Add meeting link" on the row. */
  noneLabel: string;
  /** The calls this event can have: on the row, offered while it has none. */
  available?: readonly CalendarCallKind[];
}) {
  const actual = () =>
    props.call?.kind === props.choice ? props.call : undefined;
  const sole = () => soleCalendarCall(props.available);
  const availableNames = () =>
    props.available?.length
      ? new Intl.ListFormat(formatLocale(), {
          type: 'unit',
          style: 'short',
        }).format(props.available.map(callName))
      : undefined;
  const lines = ():
    | { name: string; detail?: string; link: boolean }
    | undefined => {
    if (props.choice !== 'none') {
      const call = actual();
      return {
        name: callName(props.choice),
        detail:
          call?.url.replace(/^https?:\/\//, '') ??
          CALENDAR_CALL_LINK_STUBS[props.choice],
        link: !!call,
      };
    }
    const kind = sole();
    if (kind)
      return {
        name: t('calendar.addCall', { name: callName(kind) }),
        detail: CALENDAR_CALL_LINK_STUBS[kind],
        link: false,
      };
    const names = availableNames();
    return names
      ? { name: props.noneLabel, detail: names, link: true }
      : undefined;
  };
  return (
    <Show
      when={lines()}
      fallback={
        // One line, centred where two-line choices put their two.
        <span class="flex min-h-9 min-w-0 flex-1 items-center text-left">
          <span class="block truncate text-ink-extra-muted">
            {props.noneLabel}
          </span>
        </span>
      }
    >
      {(line) => (
        <span class="block min-w-0 flex-1 text-left">
          <span
            class="block truncate"
            classList={{ 'text-ink-extra-muted': props.choice === 'none' }}
          >
            {line().name}
          </span>
          <span
            class="block truncate text-xs"
            classList={{
              'text-ink-extra-muted': !actual(),
              'text-ink-muted': !!actual(),
            }}
            // A stub only hints at the link to come: screen readers skip it.
            aria-hidden={line().link ? undefined : 'true'}
          >
            {line().detail}
          </span>
        </span>
      )}
    </Show>
  );
}

function callName(kind: CalendarCallKind): string {
  return match(kind)
    .with('macro', () => t('calendar.macroCall'))
    .with('google_meet', () => t('calendar.googleMeet'))
    .with('microsoft_teams', () => t('calendar.microsoftTeams'))
    .exhaustive();
}

export function CallMark(props: { kind?: CalendarCallChoice }) {
  return (
    <span
      class="grid size-5 shrink-0 place-items-center text-ink-muted"
      aria-hidden="true"
    >
      <Switch fallback={<CameraIcon class="size-4.5" />}>
        <Match when={props.kind === 'macro'}>
          <MacroLogo class="size-4.5" />
        </Match>
        <Match when={props.kind === 'google_meet'}>
          <img src={googleMeetLogo} alt="" class="size-4.5" />
        </Match>
        <Match when={props.kind === 'microsoft_teams'}>
          <img src={microsoftTeamsLogo} alt="" class="size-4.5" />
        </Match>
        <Match when={props.kind === 'none'}>
          <NoCameraIcon class="size-4.5" />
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

/** The grid hover card's compact Join: the call's mark and "Join". */
export function CallJoinPreview(props: {
  call: CalendarCall;
  accountEmail?: string;
}) {
  return (
    <Button
      variant="secondary"
      size="sm"
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        joinCalendarCall(props.call, props.accountEmail);
      }}
    >
      <CallMark kind={props.call.kind} />
      {t('calendar.join')}
    </Button>
  );
}

export function CalendarCallSummary(props: {
  choice: CalendarCallChoice;
  call?: CalendarCall;
  /** The calls an editable row offers, listed while it has none. */
  available?: readonly CalendarCallKind[];
  editable?: boolean;
  /**
   * Starts the text at the row's own edge, as beside another list's icon
   * column: the hover reaches a little before the text, never over the icon.
   */
  flush?: boolean;
  start?: string;
  end?: string;
  accountEmail?: string;
  disabled?: boolean;
  expanded?: boolean;
  triggerRef?: (button: HTMLButtonElement) => void;
  onOpen?: () => void;
  /** Renders the row as another control's trigger, such as a menu's. */
  trigger?: (
    content: JSX.Element,
    label: () => string | undefined,
    tabIndex: () => number | undefined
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
  const title = () => {
    if (props.choice !== 'none') return callName(props.choice);
    const sole = soleCalendarCall(props.available);
    return sole
      ? t('calendar.addCall', { name: callName(sole) })
      : t('calendar.addMeetingLink');
  };
  // With a call to join, the row is a pointer shortcut for its Join button:
  // keyboards stop at the button only, and the row reads as the call itself.
  const joinShortcut = () => !props.editable && !!actualCall();
  const label = () => {
    if (props.editable) return `${t('calendar.conferencing')}: ${title()}`;
    return joinShortcut() ? undefined : t('calendar.joinMeeting');
  };
  const tabIndex = () => (joinShortcut() ? -1 : undefined);
  // The row's mark stays in its layout's icon column, beside the button. Its
  // first line sits over its detail line.
  useComposerRowTwoLines(() => true);
  // The row's actions lie over its end, so the text stops short of them.
  const content = () => (
    <span
      class="flex w-full min-w-0 items-start gap-2"
      classList={{
        'pr-8': !!actualCall() && props.editable,
        'pr-24': !!actualCall() && !props.editable,
      }}
    >
      <span class="block min-w-0 flex-1">
        <CallChoiceLines
          choice={props.choice}
          call={props.call}
          noneLabel={t('calendar.addMeetingLink')}
          available={props.available}
        />
      </span>
    </span>
  );
  return (
    <div class="flex min-w-0 items-start">
      <div class="relative min-w-0 flex-1">
        <Show
          when={props.trigger}
          fallback={
            <Button
              ref={props.triggerRef}
              variant="row"
              size="md"
              class={composerSelectTriggerClasses(
                cn(
                  'h-auto min-h-9 flex-col items-start justify-center gap-0 whitespace-normal py-1 text-left keyboard:focus-visible:outline-none',
                  props.flush && '-ml-2.25 w-[calc(100%+--spacing(2.25))] pl-2'
                )
              )}
              fullWidth
              disabled={props.disabled}
              tabIndex={tabIndex()}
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
          {(trigger) => trigger()(content(), label, tabIndex)}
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

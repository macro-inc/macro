import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Dialog, Panel } from '@ui';
import { createSignal, Show } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  EventReplacementController,
  EventReplacementError,
} from '../context/event-replacement-source';
import type { EventReplacementPreview } from '../core/event-replacement';
import type { CalendarTimeFormat } from '../types';
import { formatEventSchedule } from '../utils/event-schedule';

function replacementFailure(error: EventReplacementError) {
  return match(error.step)
    .with('prepare', () => t('calendar.replacementPrepareFailed'))
    .with('confirm', () => t('calendar.replacementConfirmFailed'))
    .with('check', () => t('calendar.replacementCheckFailed'))
    .exhaustive();
}

function ReplacementConfirmation(props: {
  preview: EventReplacementPreview;
  pending: boolean;
  onConfirm: () => void;
}) {
  const [accepted, setAccepted] = createSignal(false);
  return (
    <>
      <p>
        {props.preview.removeConference
          ? t('calendar.replacementNoticeNoMeeting', {
              count: props.preview.attendeeCount,
            })
          : t('calendar.replacementNoticeTeams', {
              count: props.preview.attendeeCount,
            })}
      </p>
      <label class="flex items-start gap-2">
        <input
          type="checkbox"
          checked={accepted()}
          onChange={(event) => setAccepted(event.currentTarget.checked)}
          disabled={props.pending}
        />
        <span>{t('calendar.replacementUnderstand')}</span>
      </label>
      <Button
        variant="secondary"
        disabled={props.pending || !accepted()}
        onClick={props.onConfirm}
      >
        {t('calendar.replaceEvent')}
      </Button>
    </>
  );
}

/** Pure presentation: all provider I/O and retry decisions are supplied by the owner. */
export function EventReplacementDialog(props: {
  controller: EventReplacementController;
  timeFormat: CalendarTimeFormat;
  onOpenUrl: (url: string) => void;
  onDone: () => void;
}) {
  const state = props.controller;
  return (
    <Dialog
      open={state.open()}
      onOpenChange={(open) => {
        if (!open) state.close();
      }}
      class="w-128"
    >
      <Panel depth={2} class="rounded-xl text-ink">
        <Panel.Header class="p-3">
          <Dialog.Title>{t('calendar.replaceOutlookEvent')}</Dialog.Title>
        </Panel.Header>
        <Panel.Body class="flex max-h-[75vh] flex-col gap-4 overflow-y-auto p-4 text-sm">
          <Show
            when={state.preview()}
            fallback={
              <Show when={state.error() && !state.pending()}>
                <Button
                  variant="secondary"
                  onClick={() =>
                    fireAndForget(state.prepare(), 'calendar-replacement')
                  }
                >
                  {t('calendar.reviewReplacement')}
                </Button>
              </Show>
            }
          >
            {(preview) => (
              <>
                <div class="rounded-md border border-edge-muted p-3">
                  <p class="font-medium">
                    {preview().title || t('calendar.replacementUntitled')}
                  </p>
                  <p>
                    {formatEventSchedule(
                      {
                        start: preview().startsAt,
                        end: preview().endsAt,
                        allDay: preview().allDay,
                      },
                      props.timeFormat
                    )}
                  </p>
                  <p>
                    {preview().isSeries
                      ? t('calendar.replacementSeries')
                      : t('calendar.replacementOneEvent')}
                  </p>
                </div>
                <Show
                  when={preview().status === 'complete'}
                  fallback={
                    <Show
                      when={
                        !state.confirmationAttempted() &&
                        preview().status === 'needs_confirmation'
                      }
                      fallback={
                        <>
                          <p role="status">
                            {t('calendar.replacementInProgress', {
                              done: preview().completedSteps,
                              count: preview().totalSteps,
                            })}
                          </p>
                          <div class="flex flex-wrap gap-2">
                            <Button
                              variant="ghost"
                              disabled={state.pending()}
                              onClick={() =>
                                fireAndForget(
                                  state.check(),
                                  'calendar-replacement'
                                )
                              }
                            >
                              {t('calendar.checkProgress')}
                            </Button>
                            <Button
                              variant="primary"
                              disabled={state.pending()}
                              onClick={() =>
                                fireAndForget(
                                  state.confirm(),
                                  'calendar-replacement'
                                )
                              }
                            >
                              {t('calendar.continueReplacement')}
                            </Button>
                          </div>
                        </>
                      }
                    >
                      <ReplacementConfirmation
                        preview={preview()}
                        pending={state.pending()}
                        onConfirm={() =>
                          fireAndForget(state.confirm(), 'calendar-replacement')
                        }
                      />
                    </Show>
                  }
                >
                  <p role="status">{t('calendar.replacementComplete')}</p>
                  <Button variant="secondary" onClick={props.onDone}>
                    {t('calendar.replacementDone')}
                  </Button>
                </Show>
                <div class="flex flex-wrap gap-2">
                  <Show when={preview().providerUrl}>
                    {(url) => (
                      <Button
                        variant="ghost"
                        onClick={() => props.onOpenUrl(url())}
                      >
                        {t('calendar.openOriginalInOutlook')}
                      </Button>
                    )}
                  </Show>
                  <Show when={preview().replacementUrl}>
                    {(url) => (
                      <Button
                        variant="ghost"
                        onClick={() => props.onOpenUrl(url())}
                      >
                        {t('calendar.openReplacementInOutlook')}
                      </Button>
                    )}
                  </Show>
                </div>
              </>
            )}
          </Show>
          <Show when={state.error()}>
            {(error) => (
              <div role="alert" class="text-failure">
                <p>{replacementFailure(error())}</p>
                <Show when={error().detail}>
                  {(detail) => <p>{detail()}</p>}
                </Show>
              </div>
            )}
          </Show>
          <Show when={state.pending()}>
            <p role="status">{t('calendar.checkingOutlook')}</p>
          </Show>
          <Button variant="ghost" onClick={() => state.close()}>
            {t('calendar.closeReplacement')}
          </Button>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}

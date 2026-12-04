import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import Play from '@icon/system/regular/play.svg';
import Record from '@icon/system/regular/record.svg';
import Stop from '@icon/system/regular/stop.svg';
import Trash from '@icon/system/regular/trash-simple.svg';
import { Button, cn, Tooltip } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import type { CallRecordingStatus } from '../primitives/create-call-recording';
import { createRecordingNotice } from '../primitives/create-recording-notice';
import {
  type RecordedStatus,
  RecordingStatusLabel,
  recordingStatusText,
} from './RecordingStatus';

/** A change the call's owner may make to its recording from the chip. */
type RecordingAction = 'stop' | 'resume' | 'start' | 'delete';

/** What the owner may do to a recording in `status`, given their handlers. */
function recordingActions(
  status: CallRecordingStatus,
  handlers: { stop: boolean; resume: boolean; delete: boolean }
): RecordingAction[] {
  const actions = match(status)
    .with('recording', (): (RecordingAction | false)[] => [
      handlers.stop && 'stop',
      handlers.delete && 'delete',
    ])
    .with('stopped', (): (RecordingAction | false)[] => [
      handlers.resume && 'resume',
      handlers.delete && 'delete',
    ])
    .with('discarded', (): (RecordingAction | false)[] => [
      handlers.resume && 'start',
    ])
    .with('off', (): (RecordingAction | false)[] => [])
    .exhaustive();
  return actions.filter(
    (action): action is RecordingAction => action !== false
  );
}

function actionLabel(action: RecordingAction) {
  return match(action)
    .with('stop', () => t('calls.stopRecording'))
    .with('resume', () => t('calls.resumeRecording'))
    .with('start', () => t('calls.startRecording'))
    .with('delete', () => t('calls.deleteRecording'))
    .exhaustive();
}

function actionIcon(action: RecordingAction) {
  return match(action)
    .with('stop', () => Stop)
    .with('resume', () => Play)
    .with('start', () => Record)
    .with('delete', () => Trash)
    .exhaustive();
}

/** The chip's name when its press makes the one change it offers. */
function actionChipLabel(action: RecordingAction) {
  return match(action)
    .with('stop', () => t('calls.recordingStopAction'))
    .with('resume', () => t('calls.recordingResumeAction'))
    .with('start', () => t('calls.recordingStartAction'))
    .with('delete', () => t('calls.deleteRecordingAction'))
    .exhaustive();
}

/**
 * Says whether a recorded call is being recorded, for as long as the call
 * lasts: "Recording" with a red dot, "Recording stopped" with a grey one
 * while its owner has stopped it, or "Not recording" once they deleted it
 * (after "Recording deleted" for a moment). A call that is not recorded at
 * all shows nothing. For the call's owner the chip is also where they change
 * the recording: it opens a sheet with Stop recording or Resume recording
 * and Stop and delete recording, or, with one change to make (Start recording
 * after a delete), asks for it at once; for everyone else it is a status.
 *
 * Every state draws the same element with the same box, so the chip never
 * moves or changes its frame as the recording changes: only its dot and text
 * change.
 */
export function RecordingIndicator(props: {
  status: CallRecordingStatus;
  /** Given only to someone who may stop the recording. */
  onStop?: () => void;
  /** Given only to someone who may resume it, or start it after a delete. */
  onResume?: () => void;
  /** Given only to someone who may stop it and delete what it recorded. */
  onDiscard?: () => void;
  /**
   * The owner's own change shows before the server said it happened: the
   * chip already says what it will be, and waits.
   */
  pending?: boolean;
  class?: string;
}) {
  const notice = createRecordingNotice(
    () => props.status,
    () => props.pending === true
  );
  const [open, setOpen] = createSignal(false);
  const recorded = (): RecordedStatus | undefined =>
    props.status === 'off' ? undefined : props.status;
  const owner = () => !!props.onStop || !!props.onResume || !!props.onDiscard;
  const actions = () =>
    props.pending
      ? []
      : recordingActions(props.status, {
          stop: !!props.onStop,
          resume: !!props.onResume,
          delete: !!props.onDiscard,
        });
  const description = () =>
    match(props.status)
      .with('recording', () => t('calls.recordingDescription'))
      .with('discarded', () => t('calls.notRecordingDescription'))
      .otherwise(() => t('calls.recordingStoppedDescription'));
  const run = (action: RecordingAction) => {
    match(action)
      .with('stop', () => props.onStop?.())
      .with('resume', 'start', () => props.onResume?.())
      .with('delete', () => props.onDiscard?.())
      .exhaustive();
  };
  // A change picked in the sheet is asked for once the sheet has closed:
  // its confirm is a sheet too, and one opening while this one closes leaves
  // this one stuck half closed.
  let chosen: RecordingAction | undefined;
  const choose = (action: RecordingAction) => {
    chosen = action;
    setOpen(false);
  };
  const runChosen = () => {
    const action = chosen;
    chosen = undefined;
    if (action) run(action);
  };
  const press = () => {
    const [only, ...more] = actions();
    if (!only) return;
    if (more.length === 0) return run(only);
    chosen = undefined;
    setOpen(true);
  };
  const ownerLabel = (status: RecordedStatus) => {
    const [only, ...more] = actions();
    if (only && more.length === 0) return actionChipLabel(only);
    // Named by its status alone, not the passing notice, so its name holds.
    return t('calls.recordingOptionsAction', {
      status: recordingStatusText(status, undefined),
    });
  };
  const ownerTooltip = () => {
    const [only, ...more] = actions();
    if (only && more.length === 0) return actionLabel(only);
    return t('calls.recordingOptions');
  };
  return (
    <Show when={recorded()}>
      {(status) => (
        // An opaque backing the chip's own size: the owner's button face is
        // see-through in dark mode, and a tile's border or speaking ring
        // must never show through it.
        <div
          data-call-recording-backing
          class={cn('flex items-center rounded-full bg-panel', props.class)}
        >
          <Show
            when={owner()}
            fallback={
              <Tooltip label={description()}>
                <span
                  data-call-recording-indicator={props.status}
                  role="status"
                  aria-label={description()}
                  class="inline-flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink"
                >
                  <RecordingStatusLabel status={status()} notice={notice()} />
                </span>
              </Tooltip>
            }
          >
            <MobileDrawer
              open={open()}
              onOpenChange={setOpen}
              onFinalFocus={runChosen}
              restoreFocus
              noOutsidePointerEvents
            >
              <Button
                data-call-recording-indicator={props.status}
                variant="secondary"
                size="xs"
                tooltip={ownerTooltip()}
                aria-label={ownerLabel(status())}
                aria-haspopup={actions().length > 1 ? 'dialog' : undefined}
                aria-expanded={actions().length > 1 ? open() : undefined}
                aria-busy={props.pending}
                // Not `disabled`: the waiting chip keeps its full ink, with a
                // spinner for its dot, and only ignores presses.
                aria-disabled={props.pending}
                onClick={press}
              >
                <RecordingStatusLabel
                  status={status()}
                  notice={notice()}
                  pending={props.pending}
                />
              </Button>
              <MobileDrawer.Portal>
                <MobileDrawer.Overlay />
                <MobileDrawer.Content>
                  <MobileDrawer.Handle />
                  <MobileDrawer.Title class="px-6 pb-3 text-sm font-medium">
                    {t('calls.recordingOptions')}
                  </MobileDrawer.Title>
                  <MobileDrawer.ScrollBody>
                    <MobileDrawer.Section>
                      <For each={actions()}>
                        {(action) => (
                          <MobileDrawer.Item
                            data-call-recording-action={action}
                            class={cn(
                              action === 'delete' && 'text-failure-ink'
                            )}
                            onClick={() => choose(action)}
                          >
                            <Dynamic
                              component={actionIcon(action)}
                              class="size-4 shrink-0"
                            />
                            <span class="flex-1">{actionLabel(action)}</span>
                          </MobileDrawer.Item>
                        )}
                      </For>
                    </MobileDrawer.Section>
                  </MobileDrawer.ScrollBody>
                </MobileDrawer.Content>
              </MobileDrawer.Portal>
            </MobileDrawer>
          </Show>
        </div>
      )}
    </Show>
  );
}

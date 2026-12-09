import { t } from '@app/lib/i18n';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import MicrophoneSlash from '@icon/system/regular/microphone-slash.svg';
import Screencast from '@icon/system/regular/screencast.svg';
import { Button, cn } from '@ui';
import type { RemoteParticipant } from 'livekit-client';
import { For, Show } from 'solid-js';
import { useCallContext } from '../CallContext';
import { LK_TRACK_SOURCE } from '../livekit-loader';
import { TrackView } from '../TrackView';

function PopoutTile(props: { participant: RemoteParticipant }) {
  const call = useCallContext();
  const name = () =>
    props.participant.name?.trim() ||
    getDisplayName(tryMacroId(props.participant.identity)) ||
    t('calls.guest');
  const camera = () => {
    call.trackVersion();
    const publication = props.participant.getTrackPublication(
      LK_TRACK_SOURCE.Camera
    );
    return publication?.isSubscribed && !publication.isMuted
      ? publication.track
      : undefined;
  };
  const muted = () => {
    call.trackVersion();
    return (
      props.participant.getTrackPublication(LK_TRACK_SOURCE.Microphone)
        ?.isMuted ?? true
    );
  };

  return (
    <div
      data-call-popout-tile
      class="relative flex min-h-0 items-center justify-center overflow-hidden rounded-lg border border-edge-muted bg-panel"
    >
      <Show
        when={camera()}
        fallback={
          <div class="flex size-12 items-center justify-center rounded-full bg-ink-extra-muted text-xl font-semibold text-surface">
            {name().charAt(0).toUpperCase()}
          </div>
        }
      >
        <TrackView track={camera()} fit="cover" />
      </Show>
      <Show when={call.isParticipantSpeaking(props.participant)}>
        <div
          aria-hidden="true"
          class="pointer-events-none absolute inset-0 rounded-[inherit] border-2 border-success"
        />
      </Show>
      <div class="absolute bottom-1 left-1 flex max-w-[calc(100%-0.5rem)] items-center gap-1 rounded bg-surface/70 px-1.5 py-0.5 text-xs text-ink">
        {/* No tooltips here: they would open in the main window. */}
        <Show when={muted()}>
          <MicrophoneSlash
            role="img"
            aria-label={t('calls.participantMuted', { name: name() })}
            class="size-3 shrink-0 text-failure"
          />
        </Show>
        <span class="min-w-0 truncate">{name()}</span>
      </div>
    </div>
  );
}

/**
 * The call while you present: everyone else, and a way to stop sharing.
 * Rendered into the presenter's picture-in-picture window.
 */
export function CallPresenterPopout() {
  const call = useCallContext();
  const participants = () =>
    Array.from(call.remoteParticipants().values()).filter(
      (participant) => !participant.isAgent
    );

  return (
    <div class="flex h-dvh flex-col gap-2 bg-surface p-2 text-ink">
      <div
        class={cn(
          'grid min-h-0 flex-1 auto-rows-fr gap-2',
          participants().length > 1 ? 'grid-cols-2' : 'grid-cols-1'
        )}
      >
        <For
          each={participants()}
          fallback={
            <p class="self-center text-center text-sm text-ink-muted">
              {t('calls.popoutAlone')}
            </p>
          }
        >
          {(participant) => <PopoutTile participant={participant} />}
        </For>
      </div>
      <div class="flex shrink-0 items-center justify-between gap-2">
        <span class="flex min-w-0 items-center gap-1.5 text-sm text-ink-muted">
          <Screencast class="size-4 shrink-0 text-accent" />
          <span class="truncate">{t('calls.youArePresenting')}</span>
        </span>
        <Button
          variant="danger"
          size="sm"
          onClick={() => fireAndForget(call.toggleScreenShare(), 'call-popout')}
        >
          {t('calls.stopSharing')}
        </Button>
      </div>
    </div>
  );
}

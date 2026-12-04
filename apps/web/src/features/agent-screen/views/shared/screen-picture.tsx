import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createBefore } from '@core/util/before';
import { createElementSize } from '@solid-primitives/resize-observer';
import { createEffect, type JSX, on, Show } from 'solid-js';
import { ListeningBadge } from '../../components/listening-badge';
import { ScreenOverlay } from '../../components/screen-overlay';
import { ScreenStage } from '../../components/screen-stage';
import { TakeOverPrompt } from '../../components/take-over-prompt';
import { layoutFrame, toGuestPoint } from '../../core/geometry';
import type { AgentScreenModel } from './agent-screen-model';
import { screenTitle } from './labels';

/**
 * The picture with its state overlay, wired to the session and the input
 * controller. The views put their own chrome around it; `children` adds
 * overlays such as the zoom control.
 */
export function ScreenPicture(props: {
  model: AgentScreenModel;
  class?: string;
  children?: JSX.Element;
}) {
  const { session, input } = props.model;
  let container: HTMLDivElement | undefined;
  const size = createElementSize(() => container);

  // The viewer's size feeds the coordinate mapping.
  createEffect(
    on(
      () => [size.width ?? 0, size.height ?? 0] as const,
      ([width, height]) => props.model.setContainerSize({ width, height })
    )
  );

  // Shown while a listening session runs, whoever drives: anyone looking at
  // the screen should know the agent hears it.
  const listening = createBefore(
    () => session.activity()?.listeningUntil ?? undefined
  );

  const loupe = () => {
    const at = input.loupePoint();
    const frame = session.store.frame;
    if (!at || !frame) return undefined;
    const geometry = {
      container: { width: size.width ?? 0, height: size.height ?? 0 },
      frame,
      rotation: 0 as const,
    };
    const guest = toGuestPoint(geometry, input.viewport(), at, true);
    if (!guest) return undefined;
    // Twice the view's own scale, never less than 1:1.
    const viewScale = layoutFrame(geometry, input.viewport()).scale;
    return {
      at,
      guest,
      magnification: Math.max(1, viewScale * 2),
      containerWidth: geometry.container.width,
    };
  };

  return (
    <ScreenStage
      label={screenTitle(props.model.agentName())}
      keyboardLabel={t('agentScreen.keyboardFor', {
        name: props.model.agentName(),
      })}
      frame={session.store.frame}
      transform={input.transform()}
      pictureBox={input.pictureBox()}
      driven={
        !!session.store.server?.driver && session.store.status.kind === 'live'
      }
      drivingMe={session.drivingMe()}
      ownsKeyboard={session.holdsKeyboard()}
      offersTakeOver={session.offersTakeOver()}
      takeOvers={session.store.takeOvers}
      focusOnTakeOver={!isTouchDevice()}
      stale={session.store.status.kind !== 'live'}
      loupe={loupe()}
      snapshot={(rect) => session.snapshot(rect)}
      handlers={input}
      containerRef={(element) => {
        container = element;
      }}
      frameRef={(element) => session.attach(element)}
      class={props.class}
    >
      <ScreenOverlay
        status={session.store.status}
        lastPicture={session.store.lastPicture}
        agentName={props.model.agentName()}
        onTurnOn={props.model.turnOn()}
        onRetry={() => props.model.retry()}
        onClose={props.model.close}
      />
      <Show when={props.model.takeOverPrompt.open()}>
        <TakeOverPrompt
          agentName={props.model.agentName()}
          onTakeOver={() => props.model.takeOverPrompt.accept()}
          onCancel={() => props.model.takeOverPrompt.cancel()}
        />
      </Show>
      <Show when={listening()}>
        <ListeningBadge class="pointer-events-none absolute top-2 left-2 z-10" />
      </Show>
      {props.children}
    </ScreenStage>
  );
}

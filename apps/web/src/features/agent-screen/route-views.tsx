import { t } from '@app/lib/i18n';
import { useRouteParams } from '@app/lib/split-router';
import { TraceFlow, useFlow, usePending } from '@app/observability/flow';
import { agentScreenRoute } from '@app/routes/routes';
import { useSplitDisplayName } from '@components/app/split-layout/layoutUtils';
import { withAuth } from '@components/app/split-layout/split-router/app-route-shell';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useComputersQuery,
  useSetComputerPowerMutation,
} from '@queries/computers/computers';
import {
  invalidateHarnesses,
  useHarnessesQuery,
} from '@queries/harnesses/harnesses';
import { ResultAsync } from 'neverthrow';
import { createSignal, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { agentScreenName } from './agent-name';
import {
  type ScreenCapabilities,
  ScreenCapabilitiesProvider,
  useScreenCapabilities,
} from './context/screen-context';
import { createScreenInput } from './primitives/screen-input';
import { createScreenSession } from './primitives/screen-session';
import { cachedRecord } from './queries/cached-record';
import { requestScreenTicket } from './queries/screen-tickets';
import { VNC_TRANSPORT } from './transports/vnc';
import { AgentScreen } from './views/agent-screen';
import { MobileAgentScreen } from './views/mobile/agent-screen';
import type { AgentScreenModel } from './views/shared/agent-screen-model';

const PRODUCTION_CAPABILITIES: ScreenCapabilities = {
  requestTicket: requestScreenTicket,
  transport: (kind) =>
    match(kind)
      .with('vnc', () => VNC_TRANSPORT)
      .exhaustive(),
};

function AgentScreenModelProvider(props: {
  harnessId: string;
  continueDriving: boolean;
  /** Names the split after the agent; false where the screen is a part of another view. */
  ownsSplit: boolean;
  render: (model: AgentScreenModel) => JSX.Element;
}) {
  const capabilities = useScreenCapabilities();
  const currentUserId = useUserId();
  const harnesses = useHarnessesQuery();
  const computers = useComputersQuery(() => true);
  const setPower = useSetComputerPowerMutation();

  // Kept through a failed refetch, so Take over and Turn on stay.
  const harness = () =>
    cachedRecord(harnesses, (each) => each.id === props.harnessId);
  const computer = () =>
    cachedRecord(computers, (each) => each.harnessId === props.harnessId);

  // Driving needs Manage. A computer belongs to its team, and the harness
  // list reports Manage as `owner` access for the team's owner and its admins
  // alike (crates/harnesses `ensure_may_manage`).
  const canDrive = () => harness()?.access === 'owner';
  // Until the list has loaded, nobody is known to manage: don't connect yet.
  const accessKnown = () => !harnesses.isPending;
  const agentName = () => agentScreenName(harness());
  if (props.ownsSplit) useSplitDisplayName(agentName);

  const flow = useFlow();
  const session = createScreenSession({
    harnessId: props.harnessId,
    canDrive,
    accessKnown,
    continueDriving: props.continueDriving,
    parentSpan: () => flow.span,
    transport: () => 'vnc',
    capabilities,
  });

  const [containerSize, setContainerSize] = createSignal({
    width: 0,
    height: 0,
  });
  const input = createScreenInput({
    frame: () => session.store.frame,
    container: () => containerSize(),
    // Rotation is wired through the geometry (all four quarter turns are
    // tested) but no control sets it yet: a phone's landscape is the layout.
    rotation: () => 0,
    sendsInput: session.drivingMe,
    send: (event) => session.sendInput(event),
    onHandBackHold: () => session.handBack(null),
    onPasteRefused: () =>
      session.showNotice({ code: 'pasteUnsupported', message: '' }),
  });
  // The view has loaded once the first picture shows (or it can't).
  usePending('computer.screen.first_picture', () => {
    const kind = session.store.status.kind;
    return kind === 'connecting' || kind === 'waking';
  });

  // Keys and buttons held in the guest are let go before any hand-back.
  session.setInputReleaser(() => input.releaseAll());

  const viewAgain = async () => {
    await invalidateHarnesses();
    session.retry();
  };

  const turnOn = async () => {
    const target = computer();
    if (!target) return;
    session.turningOn();
    const powered = await ResultAsync.fromPromise(
      setPower.mutateAsync({ computerId: target.id, on: true }),
      () => 'failed' as const
    );
    if (powered.isErr()) {
      session.turnOnFailed();
      toast.failure(t('agentScreen.turnOnFailed'));
      return;
    }
    session.turnedOn();
  };

  const model: AgentScreenModel = {
    harnessId: props.harnessId,
    agentName,
    canDrive,
    session,
    input,
    setContainerSize,
    driverName: () => {
      const driver = session.store.server?.driver;
      if (!driver) return undefined;
      // The server names the driver but never says who they are, except to
      // themselves.
      const own = driver.isYou ? currentUserId() : undefined;
      return (
        (own ? getDisplayName(tryMacroId(own)) : '') ||
        driver.name ||
        t('agentScreen.someoneElse')
      );
    },
    retry: () => {
      const status = session.store.status;
      if (status.kind !== 'ended' || status.reason !== 'accessRevoked') {
        session.retry();
        return;
      }
      fireAndForget(viewAgain(), 'agent-screen.view-again');
    },
    turnOn: () =>
      canDrive() && computer()
        ? () => fireAndForget(turnOn(), 'agent-screen.turn-on')
        : undefined,
  };

  return props.render(model);
}

function renderAgentScreen(model: AgentScreenModel) {
  return (
    <Show when={isTouchDevice()} fallback={<AgentScreen model={model} />}>
      <MobileAgentScreen model={model} />
    </Show>
  );
}

/**
 * The screen viewer for one agent computer. The route renders it from the
 * URL; split content (`agentScreenContent`) renders it from the component
 * registry with the same harness id.
 */
export const AgentScreenView = withAuth(
  (props: { harnessId: string; continueDriving?: boolean }) => (
    <ScreenCapabilitiesProvider value={PRODUCTION_CAPABILITIES}>
      <Show when={props.harnessId} keyed>
        {(harnessId) => (
          <TraceFlow
            name="view.agent_screen"
            attributes={{ 'harness.id': harnessId }}
          >
            <AgentScreenModelProvider
              harnessId={harnessId}
              continueDriving={props.continueDriving ?? false}
              ownsSplit
              render={renderAgentScreen}
            />
          </TraceFlow>
        )}
      </Show>
    </ScreenCapabilitiesProvider>
  )
);

/**
 * One agent computer's screen session, for a view that shows the screen as
 * one of its parts (an agent teammate's sidebar): the same session, tickets
 * and controls as the screen split, drawn by `children`.
 */
export function AgentScreenScope(props: {
  harnessId: string;
  traceName: string;
  children: (model: AgentScreenModel) => JSX.Element;
}) {
  return (
    <ScreenCapabilitiesProvider value={PRODUCTION_CAPABILITIES}>
      <Show when={props.harnessId} keyed>
        {(harnessId) => (
          <TraceFlow
            name={props.traceName}
            attributes={{ 'harness.id': harnessId }}
          >
            <AgentScreenModelProvider
              harnessId={harnessId}
              continueDriving={false}
              ownsSplit={false}
              render={props.children}
            />
          </TraceFlow>
        )}
      </Show>
    </ScreenCapabilitiesProvider>
  );
}

export function AgentScreenRouteView() {
  const params = useRouteParams(agentScreenRoute);
  return <AgentScreenView harnessId={params.harnessId ?? ''} />;
}

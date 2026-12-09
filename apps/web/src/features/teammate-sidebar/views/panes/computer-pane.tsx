import { HandBackDialog } from '@app/features/agent-screen/components/hand-back-dialog';
import { StatusPill } from '@app/features/agent-screen/components/status-pill';
import { AgentScreenScope } from '@app/features/agent-screen/route-views';
import { useOpenAgentScreen } from '@app/features/agent-screen/screen-user-action';
import type { AgentScreenModel } from '@app/features/agent-screen/views/shared/agent-screen-model';
import { driverLabel } from '@app/features/agent-screen/views/shared/labels';
import { ScreenControls } from '@app/features/agent-screen/views/shared/screen-controls';
import { ScreenPicture } from '@app/features/agent-screen/views/shared/screen-picture';
import { ComputerUsageLine } from '@app/features/settings/computers/components/computer-usage';
import { computerStatusLabel } from '@app/features/settings/computers/core/computer-display';
import { t } from '@app/lib/i18n';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import {
  useComputersQuery,
  useComputerUsageQuery,
} from '@queries/computers/computers';
import { useIsTeamAdmin } from '@queries/team/teams';
import { useTeamAgentBrowserNetworkQuery } from '@queries/team-agents/oversight';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button } from '@ui';
import { createSignal, Show } from 'solid-js';
import { match, P } from 'ts-pattern';
import { useTeammateSidebarOrThrow } from '../../context/teammate-sidebar';
import {
  type BrowserNetworkState,
  browserNetworkState,
} from '../../core/browser-network';
import { PaneHeading, PaneMessage } from './pane-states';

/**
 * The teammate's computer: its screen live (the screen viewer's own session
 * and controls), its state, how its browser reaches the web (team owners
 * and admins only), and its CPU and memory today. A teammate whose
 * computer was released, or that the viewer may not watch, says so.
 */
export function ComputerPane(props: { agent: TeamAgent }) {
  const sidebar = useTeammateSidebarOrThrow();
  const isTeamAdmin = useIsTeamAdmin();
  const computers = useComputersQuery(() => !!props.agent.computerId);
  const usage = useComputerUsageQuery(() => !!props.agent.computerId);
  const browserNetwork = useTeamAgentBrowserNetworkQuery(
    () => props.agent.userId,
    () => !!props.agent.computerId && isTeamAdmin(props.agent.teamId)
  );
  const network = () =>
    browserNetwork.isSuccess
      ? browserNetworkState(browserNetwork.data.entries)
      : undefined;

  const computer = () =>
    computers.isSuccess
      ? computers.data.find((each) => each.id === props.agent.computerId)
      : undefined;
  const computerUsage = () =>
    usage.isSuccess
      ? usage.data.find((each) => each.computerId === props.agent.computerId)
      : undefined;
  const released = () =>
    !props.agent.computerId ||
    props.agent.status === 'released' ||
    computer()?.status === 'released';

  return (
    <div data-teammate-computer class="flex min-h-0 flex-1 flex-col">
      <PaneHeading
        title={t('teammateSidebar.computer')}
        detail={
          <Show when={computer()}>
            {(current) => computerStatusLabel(current()).label}
          </Show>
        }
      />
      <Show
        when={!released()}
        fallback={
          <PaneMessage
            title={t('teammateSidebar.computerReleased')}
            description={t('teammateSidebar.computerReleasedDescription', {
              name: props.agent.name,
            })}
          />
        }
      >
        <div class="flex min-h-0 flex-col gap-4 overflow-y-auto px-4 pb-4">
          <Show
            when={sidebar.harnessId()}
            fallback={
              <PaneMessage
                title={t('teammateSidebar.screenUnavailable')}
                description={t('teammateSidebar.screenUnavailableDescription')}
              />
            }
          >
            {(harnessId) => (
              <AgentScreenScope
                harnessId={harnessId()}
                traceName="view.teammate_sidebar.screen"
              >
                {(model) => <EmbeddedScreen model={model} />}
              </AgentScreenScope>
            )}
          </Show>
          <Show when={computer()}>
            {(current) => (
              <dl class="flex flex-col gap-2 text-sm">
                <div class="flex justify-between gap-3">
                  <dt class="text-ink-muted">
                    {t('teammateSidebar.computerSize')}
                  </dt>
                  <dd class="min-w-0 truncate text-right text-ink">
                    {t('teammateSidebar.machineSpecs', {
                      cpus: current().vcpus,
                      memory: current().memoryGib,
                      disk: current().diskGib,
                    })}
                  </dd>
                </div>
                <Show when={network()}>
                  {(state) => (
                    <div class="flex justify-between gap-3">
                      <dt class="text-ink-muted">
                        {t('teammateSidebar.network')}
                      </dt>
                      <dd
                        data-teammate-network={state().kind}
                        class="min-w-0 truncate text-right text-ink"
                      >
                        {networkLabel(state())}
                      </dd>
                    </div>
                  )}
                </Show>
                <Show when={computerUsage()}>
                  {(today) => (
                    <div class="@container -ml-4">
                      <ComputerUsageLine computer={current()} usage={today()} />
                    </div>
                  )}
                </Show>
              </dl>
            )}
          </Show>
        </div>
      </Show>
    </div>
  );
}

function networkLabel(state: BrowserNetworkState): string {
  return match(state)
    .with({ kind: 'residential', country: null }, () =>
      t('teammateSidebar.networkResidential')
    )
    .with({ kind: 'residential', country: P.string }, ({ country }) =>
      t('teammateSidebar.networkResidentialIn', { country })
    )
    .with({ kind: 'direct', reason: 'noResidentialIp' }, () =>
      t('teammateSidebar.networkDirectNoResidentialIp')
    )
    .with({ kind: 'direct', reason: 'unreachable' }, () =>
      t('teammateSidebar.networkDirectUnreachable')
    )
    .with({ kind: 'direct', reason: 'probeFailed' }, () =>
      t('teammateSidebar.networkDirectProbeFailed')
    )
    .with({ kind: 'direct', reason: 'forwarderExited' }, () =>
      t('teammateSidebar.networkDirectForwarderExited')
    )
    .with({ kind: 'direct', reason: null }, () =>
      t('teammateSidebar.networkDirect')
    )
    .exhaustive();
}

/** The live picture in the sidebar, with the screen viewer's own controls. */
function EmbeddedScreen(props: { model: AgentScreenModel }) {
  const openScreen = useOpenAgentScreen();
  const [handingBack, setHandingBack] = createSignal(false);
  const session = () => props.model.session;

  return (
    <div class="flex flex-col gap-2">
      <div class="flex min-w-0 items-center gap-2">
        <StatusPill
          status={session().store.status}
          driver={driverLabel(
            session().drivingMe() ||
              session().resumingDrive() ||
              session().drivingInThisTab(),
            session().drivingElsewhere(),
            props.model.driverName()
          )}
        />
        <span class="grow" />
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label={t('teammateSidebar.openScreen')}
          tooltip={t('teammateSidebar.openScreen')}
          onClick={() =>
            // Driving here, the drive goes with the screen.
            openScreen(props.model.harnessId, {
              continueDriving: session().drivingMe(),
            })
          }
        >
          <ArrowSquareOutIcon class="size-4" />
        </Button>
      </div>
      <ScreenPicture
        model={props.model}
        class="@container/screen aspect-video w-full shrink-0 rounded-lg"
      />
      <ScreenControls
        model={props.model}
        onHandBack={() => setHandingBack(true)}
      />
      <HandBackDialog
        open={handingBack()}
        agentName={props.model.agentName()}
        onClose={() => setHandingBack(false)}
        onHandBack={() => {
          setHandingBack(false);
          session().handBack(null);
        }}
      />
    </div>
  );
}

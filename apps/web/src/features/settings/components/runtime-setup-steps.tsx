import {
  type BundledRuntime,
  machineSetupRoute,
} from '@app/features/local-runtime/core/setup';
import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type JSX, Match, Show, Switch } from 'solid-js';
import { ThisComputerRuntime } from './local-runtime-card';
import { InstallSteps } from './runtime-setup-steps-install';

export {
  SetupField,
  SetupLink,
  SetupStep,
} from './runtime-setup-steps-install';

/** What this computer's guided setup is given. */
export type ThisComputerSetup = {
  defaultWorkspace: string | undefined;
  createsAgent: boolean;
  onConnected: (harnessId: string | undefined) => void;
};

/**
 * How to set up a machine, around the live pairing-code form. On the desktop
 * app with its bundled macrod, this computer is set up in place (no download,
 * no pairing code) and the install steps stay one click away for another
 * machine; on the web, or a desktop build without the daemon, the install
 * steps show directly. The page owns the probe and the choice so its footer
 * can follow along (`machineSetupRoute`).
 */
export function RuntimeSetupSteps(props: {
  bundled: BundledRuntime;
  /** Whether the user chose to connect a machine other than this one. */
  otherMachine: boolean;
  onOtherMachine: (otherMachine: boolean) => void;
  /** This computer's guided setup; the bundled-daemon card by default. */
  thisComputer?: (setup: ThisComputerSetup) => JSX.Element;
  /**
   * Connect this computer without making an agent (the agent editor binds
   * the agent it is editing); defaults to making one.
   */
  createsAgent?: boolean;
  /** This computer's runtime once it is connected. */
  onConnected?: (harnessId: string | undefined) => void;
  children: JSX.Element;
}) {
  const route = () => machineSetupRoute(props.bundled, props.otherMachine);
  const defaultWorkspace = () =>
    props.bundled.kind === 'available'
      ? props.bundled.defaultWorkspace
      : undefined;
  const thisComputer = () => {
    const setup: ThisComputerSetup = {
      defaultWorkspace: defaultWorkspace(),
      createsAgent: props.createsAgent ?? true,
      onConnected: (harnessId) => props.onConnected?.(harnessId),
    };
    return (
      props.thisComputer?.(setup) ?? (
        <ThisComputerRuntime
          defaultWorkspace={setup.defaultWorkspace}
          createsAgent={setup.createsAgent}
          onConnected={setup.onConnected}
        />
      )
    );
  };

  return (
    <Switch>
      <Match when={route() === 'checking'}>
        <Skeleton.Root label={t('localRuntime.thisComputerChecking')}>
          <Skeleton.Text lines={3} size="sm" widths={['1/3', 'full', '2/3']} />
        </Skeleton.Root>
      </Match>
      <Match when={route() === 'this-computer'}>
        <div class="flex flex-col gap-6">
          <section
            aria-label={t('localRuntime.thisComputer')}
            class="flex flex-col gap-3"
          >
            <div>
              <h2 class="text-sm font-medium text-ink">
                {t('localRuntime.thisComputer')}
              </h2>
              <p class="mt-1 text-sm leading-relaxed text-ink-muted">
                {t('localRuntime.thisComputerDescription')}
              </p>
            </div>
            <div class="rounded-xl border border-edge-muted">
              {thisComputer()}
            </div>
          </section>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            class="self-start"
            onClick={() => props.onOtherMachine(true)}
          >
            {t('localRuntime.connectOtherMachine')}
          </Button>
        </div>
      </Match>
      <Match when={route() === 'install'}>
        <div class="flex flex-col gap-6">
          <Show when={props.bundled.kind === 'available'}>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              class="self-start"
              onClick={() => props.onOtherMachine(false)}
            >
              {t('localRuntime.setUpThisComputer')}
            </Button>
          </Show>
          <InstallSteps>{props.children}</InstallSteps>
        </div>
      </Match>
    </Switch>
  );
}

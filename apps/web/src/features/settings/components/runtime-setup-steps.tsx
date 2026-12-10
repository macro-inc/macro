import {
  type BundledRuntime,
  machineSetupRoute,
} from '@app/features/local-runtime/core/setup';
import { t } from '@app/lib/i18n';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import { Button, cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type JSX, Match, Show, Switch } from 'solid-js';
import { ThisComputerRuntime } from './local-runtime-card';

/** One numbered step in a connection guide; steps share a connecting rail. */
export function SetupStep(props: {
  number: number;
  title: string;
  children: JSX.Element;
}) {
  return (
    <li class="relative grid grid-cols-[1.75rem_minmax(0,1fr)] gap-3 pb-7 last:pb-0 before:absolute before:top-9 before:bottom-2 before:left-[13px] before:w-px before:bg-edge-muted last:before:hidden">
      <span
        aria-hidden="true"
        class="flex size-7 items-center justify-center rounded-full border border-edge-muted text-xs font-medium text-ink-muted"
      >
        {props.number}
      </span>
      <div class="min-w-0 pt-0.5">
        <h2 class="text-sm font-medium text-ink">{props.title}</h2>
        <div class="mt-2 flex flex-col gap-3 text-sm leading-relaxed text-ink-muted">
          {props.children}
        </div>
      </div>
    </li>
  );
}

/** An external link out of a setup step, e.g. to download or a dashboard. */
export function SetupLink(props: { href: string; children: JSX.Element }) {
  return (
    <a
      href={props.href}
      target="_blank"
      rel="noopener noreferrer"
      class="inline-flex w-fit items-center gap-1.5 rounded-lg border border-edge-muted px-3 py-2 text-xs font-medium text-ink hover:bg-ink/5 focus-visible:outline-accent"
    >
      {props.children} <ArrowUpRightIcon aria-hidden="true" class="size-3.5" />
    </a>
  );
}

/** The bordered box around a guide's input, matching the pairing-code field. */
export function SetupField(props: { class?: string; children: JSX.Element }) {
  return (
    <div
      class={cn(
        'flex min-w-0 items-center gap-2 rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-2 transition-colors focus-within:border-accent',
        props.class
      )}
    >
      {props.children}
    </div>
  );
}

const INSTALL_SCRIPT_BASE =
  'https://raw.githubusercontent.com/macro-inc/macro/main/crates/ai/teammates/macrod/install';

/** A shell command to type, behind its prompt; long commands wrap. */
function SetupCommand(props: { prompt: string; command: string }) {
  return (
    <div class="flex gap-2 rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-2 font-mono text-sm text-ink">
      <span aria-hidden="true" class="select-none text-ink-extra-muted">
        {props.prompt}
      </span>
      <code class="min-w-0 [overflow-wrap:anywhere]">{props.command}</code>
    </div>
  );
}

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

/** Installation instructions surrounding the live pairing-code form. */
function InstallSteps(props: { children: JSX.Element }) {
  return (
    <ol aria-label="Machine setup steps" class="list-none">
      <SetupStep number={1} title="Install macrod">
        <p>On macOS or Linux, run in a terminal:</p>
        <SetupCommand
          prompt="$"
          command={`curl -fsSL ${INSTALL_SCRIPT_BASE}/install.sh | sh`}
        />
        <p>On Windows, run in PowerShell:</p>
        <SetupCommand
          prompt=">"
          command={`irm ${INSTALL_SCRIPT_BASE}/install.ps1 | iex`}
        />
        <p>Run it again later to update macrod.</p>
      </SetupStep>
      <SetupStep number={2} title="Run macrod">
        <p>
          Open a terminal in the folder where macrod should keep its
          configuration and run:
        </p>
        <SetupCommand prompt="$" command="macrod" />
        <p>
          Choose your agent, workspace, and access in Quickstart, then select{' '}
          <span class="font-medium text-ink">Create and pair</span>. Keep macrod
          running.
        </p>
      </SetupStep>
      <SetupStep number={3} title="Enter your pairing code">
        <p>
          Enter the device code from your terminal to review and connect this
          machine.
        </p>
        {props.children}
      </SetupStep>
    </ol>
  );
}

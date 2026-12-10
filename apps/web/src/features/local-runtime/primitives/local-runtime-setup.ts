import { thrownResultErrorHasCode } from '@core/util/result';
import type { MacrodDetectedAgent, MacrodStatus } from '@macro/tauri/macrod';
import { type Span, Telemetry } from '@macro-inc/observability';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import {
  agentHandle,
  chooseModel,
  errorMessage,
  offeredAgents,
  type ReadyAgent,
  type SetupCapabilities,
  type SetupChoices,
  type SetupState,
  type SetupStep,
} from '../core/setup';

/**
 * A freshly paired runtime reports its catalog only after its first
 * heartbeat, so a new agent's model load retries for a little while.
 */
const MODEL_LOAD_ATTEMPTS = 10;
const MODEL_LOAD_INTERVAL_MS = 1500;

const FALLBACK_ERRORS: Record<SetupStep, string> = {
  detect: 'Could not look for agents on this computer.',
  connect: 'Could not connect this computer to your account.',
  agent: 'Could not create your agent.',
};

/** What step 3 says when the new runtime's agent never answers its probe. */
export function agentDidNotAnswer(agentName: string): string {
  return `${agentName} didn't answer. Check that it's installed and signed in on this computer, then try again.`;
}

/**
 * Runs the local runtime setup steps and exposes their progress. A failed
 * step can be retried; once the daemon is connected, a retry resumes at the
 * agent step instead of re-pairing.
 */
export function createLocalRuntimeSetup(
  caps: SetupCapabilities,
  options: {
    /**
     * Whether setup ends by making a Macro agent on the runtime; off for the
     * agent editor, which binds the agent it is editing instead.
     */
    createsAgent?: boolean;
    /** Connect-only setup's runtime, as soon as it is connected. */
    onConnected?: (harnessId: string) => void;
  } = {}
) {
  const createsAgent = options.createsAgent ?? true;
  const [state, setState] = createSignal<SetupState>({ kind: 'idle' });
  const [agents, setAgents] = createSignal<MacrodDetectedAgent[]>();
  const [scanning, setScanning] = createSignal(false);
  /** The running daemon once connect succeeded, for resuming. */
  let connected: MacrodStatus | undefined;
  let lastChoices: SetupChoices = { fullAccess: false };

  const attempt = async <T>(
    step: SetupStep,
    parent: Span,
    work: (span: Span) => Promise<T>
  ): Promise<Result<T, string>> => {
    setState({ kind: 'running', step });
    // Error messages can carry local paths, so the span records only the
    // outcome; the user sees the message.
    const span = parent.span(`local_runtime.setup.${step}`);
    const result = await span.run(
      async () =>
        await ResultAsync.fromPromise(work(span), (error) =>
          errorMessage(error, FALLBACK_ERRORS[step])
        )
    );
    span.setAttr('local_runtime.outcome', result.isOk() ? 'success' : 'error');
    span.end();
    if (result.isErr()) {
      setState({ kind: 'failed', step, message: result.error });
    }
    return result;
  };

  /** Look for installed agents without running setup, for the options. */
  const scan = async (): Promise<MacrodDetectedAgent[]> => {
    setScanning(true);
    const result = await ResultAsync.fromPromise(caps.detectAgents(), () => []);
    setScanning(false);
    const found = offeredAgents(result.isOk() ? result.value : []);
    setAgents(found);
    // A rescan that finds an agent leaves "no agents" for the Set up choice.
    if (found.length > 0 && state().kind === 'no-agents') {
      setState({ kind: 'idle' });
    }
    return found;
  };

  const connect = async (
    choices: SetupChoices,
    parent: Span
  ): Promise<Result<MacrodStatus, string>> => {
    const found = await attempt('detect', parent, async () => {
      // Unlike `scan`, a detection that fails here fails the step with its
      // error instead of reading as no agents.
      const offered = offeredAgents(await caps.detectAgents());
      setAgents(offered);
      return choices.agentId
        ? offered.find((agent) => agent.id === choices.agentId)
        : offered[0];
    });
    if (found.isErr()) return err(found.error);
    const agent = found.value;
    if (!agent) {
      setState({ kind: 'no-agents' });
      return err('no-agents');
    }

    return await attempt('connect', parent, async (span) => {
      await caps.startDaemon({
        agent: agent.id,
        workspace: choices.workspace?.trim() || undefined,
      });
      return await span.run(() =>
        caps.waitForRunning((phase) =>
          setState({ kind: 'running', step: 'connect', phase })
        )
      );
    });
  };

  const loadModel = async (
    harnessId: string,
    agentName: string,
    parent: Span
  ): Promise<string> => {
    let lastError: unknown;
    for (let tries = 0; tries < MODEL_LOAD_ATTEMPTS; tries++) {
      if (tries > 0) await caps.sleep(MODEL_LOAD_INTERVAL_MS);
      const result = await ResultAsync.fromPromise(
        parent.run(() => caps.loadModels(harnessId)),
        (error) => error
      );
      if (result.isErr()) {
        // A refusal is final; only a runtime still coming online is worth
        // waiting for.
        if (thrownResultErrorHasCode(result.error, 'FORBIDDEN')) {
          throw result.error;
        }
        lastError = result.error;
        continue;
      }
      // It answered: an empty catalog from here on is not a failed probe.
      lastError = undefined;
      const model = chooseModel(result.value);
      if (model) return model;
    }
    if (lastError === undefined) {
      throw new Error('Your agent did not report any models.');
    }
    // The raw failure (a gateway timeout, say) means nothing to the user;
    // the span keeps that the probe failed, the message says what to check.
    parent.setAttr('local_runtime.model_probe', 'failed');
    parent.setAttr(
      'local_runtime.model_probe_error',
      lastError instanceof Error ? lastError.name : typeof lastError
    );
    throw new Error(agentDidNotAnswer(agentName));
  };

  /**
   * Reuse an agent already bound to this runtime, or create one; `undefined`
   * when the runtime belongs to another account.
   */
  /**
   * Check the signed-in user may use the connected runtime and apply its
   * access choice; the runtime's id, or `undefined` when it belongs to
   * another account.
   */
  const prepareRuntime = async (
    status: MacrodStatus,
    choices: SetupChoices,
    parent: Span
  ): Promise<string | undefined> => {
    const harnessId = status.harnessId;
    if (!harnessId) throw new Error('This computer is not connected yet.');
    // The daemon keeps the first pairing made on this computer, whoever is
    // signed in now. Every call below would be refused (403) for a runtime
    // the user can't use, so stop here instead of waiting out the retries.
    if (!(await parent.run(() => caps.canUseRuntime(harnessId)))) {
      parent.setAttr('local_runtime.runtime_usable', false);
      return undefined;
    }
    // Bypass is a setting on the runtime itself; an agent can only choose it
    // once the runtime allows it.
    if (choices.fullAccess) {
      await parent.run(() => caps.allowPermissionBypass(harnessId));
    }
    return harnessId;
  };

  const ensureAgent = async (
    status: MacrodStatus,
    choices: SetupChoices,
    parent: Span
  ): Promise<ReadyAgent | undefined> => {
    const harnessId = await prepareRuntime(status, choices, parent);
    if (!harnessId) return undefined;
    const existing = (await parent.run(() => caps.listAgents())).find(
      (agent) => agent.harnessId === harnessId
    );
    if (existing) return existing;
    const name = status.agentName ?? 'Local agent';
    const defaultModel = await loadModel(harnessId, name, parent);
    return await parent.run(() =>
      caps.createAgent({
        name,
        handle: agentHandle(name),
        description: `Runs ${name} on this computer with your own login.`,
        harnessId,
        defaultModel,
        autoAcceptPermissions: choices.fullAccess,
      })
    );
  };

  const finish = async (
    status: MacrodStatus,
    choices: SetupChoices,
    parent: Span
  ) => {
    if (!createsAgent) {
      const runtime = await attempt('connect', parent, (span) =>
        prepareRuntime(status, choices, span)
      );
      if (runtime.isErr()) return;
      if (!runtime.value) {
        setState({ kind: 'other-account', step: 'connect' });
        return;
      }
      setState({
        kind: 'connected',
        harnessId: runtime.value,
        workspace: status.workspace,
      });
      options.onConnected?.(runtime.value);
      return;
    }
    const agent = await attempt('agent', parent, (span) =>
      ensureAgent(status, choices, span)
    );
    if (agent.isErr()) return;
    if (!agent.value) {
      // The setup span records the outcome as this state's kind.
      setState({ kind: 'other-account', step: 'agent' });
      return;
    }
    setState({
      kind: 'ready',
      agent: agent.value,
      workspace: status.workspace,
    });
  };

  // Every step sets a running state synchronously as it starts, so this
  // also covers the moment between one step finishing and the next.
  const inProgress = () => state().kind === 'running';

  /** Run every step, or resume after the daemon already connected. */
  const run = async (choices: SetupChoices = lastChoices) => {
    if (inProgress()) return;
    lastChoices = choices;
    // One trace per attempt, each step a child span.
    const span = Telemetry.span('local_runtime.setup');
    span.setAttr('local_runtime.resumed', connected !== undefined);
    await span.run(async () => {
      const status: Result<MacrodStatus, string> = connected
        ? ok(connected)
        : await connect(choices, span);
      if (status.isOk()) {
        connected = status.value;
        if (status.value.harnessId) {
          span.setAttr('harness.id', status.value.harnessId);
        }
        if (status.value.agentId) {
          span.setAttr('local_runtime.agent', status.value.agentId);
        }
        await finish(status.value, choices, span);
      }
    });
    span.setAttr('local_runtime.outcome', state().kind);
    span.end();
  };

  /** Start over from detection, e.g. after changing the options. */
  const restart = async (choices: SetupChoices) => {
    if (inProgress()) return;
    connected = undefined;
    await run(choices);
  };

  /** Finish setup for a daemon that is already running. */
  const adopt = async (status: MacrodStatus, choices: SetupChoices) => {
    if (inProgress()) return;
    connected = status;
    await run(choices);
  };

  return { state, agents, scanning, scan, run, restart, adopt };
}

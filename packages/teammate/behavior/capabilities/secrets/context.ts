/**
 * The secrets area's context: the vault client, the clipboard and the poll
 * schedule, built once. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { waitForDisplay } from '../../context/desktop-ready.ts';
import type { Base } from '../../context/index.ts';
import { workLogPorts } from '../work-log/context.ts';
import { attributionProblem, mintWakeId } from './attribution.ts';
import { xClipboard } from './clipboard.ts';
import { wakeVariable } from './config.ts';
import { polling, type SecretsPorts } from './ports.ts';
import { vault } from './vault.ts';

const randomBytes = (): Uint8Array =>
  crypto.getRandomValues(new Uint8Array(10));

/**
 * The wake a call belongs to. A script's process is given it by the running
 * agent; anything else (the agent's own polling, `bin/agent` from a shell)
 * runs outside any wake, and mints a fresh id for each call.
 */
const wakeIds = (
  given: string | undefined,
  clock: Base['clock']
): (() => string) => {
  if (given === undefined || given === '')
    return () => mintWakeId(clock.now(), randomBytes());
  if (attributionProblem(given, clock.now()) === 'not a UUIDv7')
    return () => {
      throw new Error(`${wakeVariable} is not a UUIDv7`);
    };
  return () => given;
};

/**
 * The vault client as the agent: the storage service's address and its
 * key (in a script's process, the relay's), its team, and ids per call.
 */
export const agentVault = (
  { macro, clock }: Pick<Base, 'macro' | 'clock'>,
  wakeId: () => string
) => {
  let team: Promise<string> | undefined;
  return vault({
    fetch: (request) => fetch(request),
    // In a script's process this is the relay, which swaps its capability for the agent's key.
    endpoint: async () => {
      const client = (await macro())._client;
      const auth = client.authConfig;
      if (auth.type !== 'user' || typeof auth.apiKey !== 'string')
        throw new Error("the vault takes the agent's user API key");
      return { origin: client.hosts.storage, key: auth.apiKey };
    },
    team: () => {
      team ??= macro()
        .then((client) => client.teams.current())
        .then(({ id }) => id);
      return team;
    },
    wakeId,
    operationId: () => mintWakeId(clock.now(), randomBytes()),
    clock,
    jitter: () =>
      (crypto.getRandomValues(new Uint32Array(1))[0] ?? 0) / 2 ** 32,
  });
};

export const secretsContext = (
  {
    macro,
    shell,
    clock,
    relay,
    trace,
    log,
  }: Pick<Base, 'macro' | 'shell' | 'clock' | 'relay' | 'trace' | 'log'>,
  schedules: Pick<Schedules, 'set' | 'list' | 'remove' | 'pause'>
) => {
  const secrets: SecretsPorts = {
    workLog: workLogPorts({ relay, trace, log }),
    vault: agentVault(
      { macro, clock },
      wakeIds(process.env[wakeVariable], clock)
    ),
    clipboard: xClipboard({
      shell,
      clock,
      ready: () => waitForDisplay(process.env.DISPLAY),
    }),
    monotonic: () => performance.now(),
    random: { bytes: (count) => crypto.getRandomValues(new Uint8Array(count)) },
    polling: polling(schedules),
  };
  return behavior<Base>().decorate({ secrets });
};

export type SecretsContext = ContextOf<ReturnType<typeof secretsContext>>;

/**
 * Settings: the parts of how you behave that your code decides, which you
 * can read and change yourself (`config/behavior.json`, `registry.ts`).
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import { type CommitOutcome, commit as commitChanges } from '../git/git.ts';
import { limits } from '../heartbeat/config.ts';
import { type RepositoryNeeds, repositoryOf } from '../heartbeat/live.ts';
import type { BehaviorSettingsPorts, SettingsContext } from './context.ts';
import {
  BehaviorSettings,
  behaviorFile,
  behaviorText,
  defaultSettings,
  SettingKey,
  type SettingValue,
  settingDocs,
} from './registry.ts';

type Needs = {
  readonly behaviorSettings: BehaviorSettingsPorts;
  readonly trace: Trace;
};

/** What a setting takes, for a refusal: a boolean, or a whole number in its bounds. */
const valueKind = (key: SettingKey): string => {
  const shape = BehaviorSettings.shape[key].unwrap();
  if (shape instanceof z.ZodNumber)
    return `a whole number from ${shape.minValue} to ${shape.maxValue}`;
  return typeof defaultSettings[key];
};

/** One setting as it stands. */
export type SettingLine = {
  readonly key: SettingKey;
  readonly value: SettingValue;
  readonly default: SettingValue;
  readonly description: string;
};

/**
 * Every setting of how you behave that your code decides, with its value now,
 * its default and what it does. `problem` says why `config/behavior.json`
 * wasn't wholly used, when it wasn't.
 */
export const mySettings = ({
  behaviorSettings,
  trace,
}: Needs): Promise<{
  readonly settings: readonly SettingLine[];
  readonly problem?: string;
}> =>
  trace('agent.settings.read', async (span) => {
    const { settings, problem } = await behaviorSettings.read();
    span.set('agent.settings.problem', problem !== undefined);
    const lines = SettingKey.options.map((key) => ({
      key,
      value: settings[key],
      default: defaultSettings[key],
      description: settingDocs[key].description,
    }));
    return problem === undefined
      ? { settings: lines }
      : { settings: lines, problem };
  });

/** How a setting's change was committed: git's `commit` on `config/behavior.json` alone. */
type CommitSetting = (subject: string) => Promise<CommitOutcome>;

/** One setting changed: the value now in force, the one before, and its commit. */
export type SettingChanged = {
  readonly key: SettingKey;
  readonly value: SettingValue;
  readonly previous: SettingValue;
  /**
   * The change's own commit, `chore(settings): set <key> to <value>`, of
   * `config/behavior.json` only: `committed` with its SHA, `nothing-to-commit`
   * when the value was already this, or `locked`/`failed` when it is left
   * uncommitted (commit it with git's `commit` before applying a migration).
   */
  readonly commit: CommitOutcome;
};

/** `setMySetting`'s work, with the commit given: the capability commits through the agent's own git. */
export const changeSetting = (
  {
    behaviorSettings,
    trace,
    commit,
  }: Needs & { readonly commit: CommitSetting },
  input: { readonly key: SettingKey; readonly value: SettingValue }
): Promise<SettingChanged> =>
  trace('agent.settings.set', async (span) => {
    const key = SettingKey.safeParse(input.key);
    if (!key.success)
      throw new Error(
        `no setting ${JSON.stringify(input.key)}: the settings are ${SettingKey.options.join(', ')}`
      );
    span.set('agent.settings.key', key.data);

    const before = await behaviorSettings.read();
    const next = BehaviorSettings.safeParse({
      ...before.settings,
      [key.data]: input.value,
    });
    if (input.value === undefined || !next.success)
      throw new Error(
        `${key.data} takes ${valueKind(key.data)}, not ${JSON.stringify(input.value)}`
      );
    await behaviorSettings.write(behaviorText(next.data));

    // The confirmation is what the readers will read, not what was written.
    const after = await behaviorSettings.read();
    const value = after.settings[key.data];
    span.set('agent.settings.changed', value !== before.settings[key.data]);
    if (value !== input.value) {
      span.fail?.('not_applied');
      throw new Error(
        `${key.data} still reads ${value}: ${after.problem ?? 'the file did not take the change'}`
      );
    }
    // Its own commit, so a settings change never leaves the brain dirty (a
    // migration that touches the file would refuse to run).
    const committed = await commit(`set ${key.data} to ${String(value)}`);
    span.set('agent.settings.commit', committed.result);
    return {
      key: key.data,
      value,
      previous: before.settings[key.data],
      commit: committed,
    };
  });

/**
 * Changes one setting (`mySettings` lists them) and confirms it: writes
 * `config/behavior.json`, reads it back, commits that file alone
 * (`chore(settings): set <key> to <value>`; it doesn't push), and returns
 * the value now in force, the one before and the commit. Throws for a key
 * that isn't a setting or a value it can't take.
 *
 * When your owner asks you to behave differently, record the instruction as
 * always (`AGENT.md`'s standing instructions, your notes); if a setting
 * governs that behavior, also change it here, and tell your owner it took
 * effect. An instruction alone doesn't change what your code does.
 */
export const setMySetting = (
  context: Needs & RepositoryNeeds,
  input: { readonly key: SettingKey; readonly value: SettingValue }
): Promise<SettingChanged> =>
  changeSetting(
    {
      behaviorSettings: context.behaviorSettings,
      trace: context.trace,
      commit: (subject) =>
        commitChanges(
          repositoryOf(context),
          { type: 'chore', scope: 'settings', subject, paths: [behaviorFile] },
          limits.commitLockWait
        ),
    },
    input
  );

export const settingsModule = module({
  name: 'settings',
  summary:
    'How you behave where your code decides it (greeting on calls, the typing indicator, mail reports, how fast you type in the browser): read your settings and change one when your owner asks.',
  file: import.meta.path,
  functions: { mySettings, setMySetting },
});

export const settingsCapabilities = behavior<
  SettingsContext & RepositoryNeeds
>().capability(settingsModule);

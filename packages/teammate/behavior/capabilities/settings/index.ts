/**
 * Settings: the parts of how you behave that your code decides, which you
 * can read and change yourself (`config/behavior.json`, `registry.ts`).
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import type { BehaviorSettingsPorts, SettingsContext } from './context.ts';
import {
  BehaviorSettings,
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

/**
 * Changes one setting (`mySettings` lists them) and confirms it: writes
 * `config/behavior.json`, reads it back, and returns the value now in force
 * and the one before. Throws for a key that isn't a setting or a value it
 * can't take.
 *
 * When your owner asks you to behave differently, record the instruction as
 * always (`AGENT.md`'s standing instructions, your notes); if a setting
 * governs that behavior, also change it here, and tell your owner it took
 * effect. An instruction alone doesn't change what your code does.
 */
export const setMySetting = (
  { behaviorSettings, trace }: Needs,
  input: { readonly key: SettingKey; readonly value: SettingValue }
): Promise<{
  readonly key: SettingKey;
  readonly value: SettingValue;
  readonly previous: SettingValue;
}> =>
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
    return { key: key.data, value, previous: before.settings[key.data] };
  });

export const settingsModule = module({
  name: 'settings',
  summary:
    'How you behave where your code decides it (greeting on calls, the typing indicator, mail reports, how fast you type in the browser): read your settings and change one when your owner asks.',
  file: import.meta.path,
  functions: { mySettings, setMySetting },
});

export const settingsCapabilities =
  behavior<SettingsContext>().capability(settingsModule);

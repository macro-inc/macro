/**
 * Settings: the parts of how you behave that your code decides, which you
 * can read and change yourself (`registry.ts`): the behavior settings in
 * `config/behavior.json`, and your call voice in `config/voice.json`.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { match, P } from 'ts-pattern';
import { z } from 'zod';
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import { voiceFile } from '../calls/config.ts';
import { defaultVoice } from '../calls/voices.ts';
import { type CommitOutcome, commitHeld } from '../git/git.ts';
import { limits } from '../heartbeat/config.ts';
import { type RepositoryNeeds, repositoryOf } from '../heartbeat/live.ts';
import type { ProfileContext } from '../profile/context.ts';
import { setVoice, type VoiceNeeds } from '../profile/index.ts';
import type {
  BehaviorSettingsPorts,
  SettingsContext,
  VoiceSettingPorts,
} from './context.ts';
import {
  type BehaviorSettingKey,
  BehaviorSettings,
  behaviorFile,
  behaviorText,
  defaultSettings,
  isBehaviorSettingKey,
  SettingKey,
  type SettingValue,
  settingDocs,
  voiceSettingKey,
} from './registry.ts';

type Needs = VoiceNeeds & {
  readonly behaviorSettings: BehaviorSettingsPorts;
  readonly voiceSetting: VoiceSettingPorts;
  readonly trace: Trace;
};

/** What a behavior setting takes, for a refusal: a boolean, or a whole number in its bounds. */
const valueKind = (key: BehaviorSettingKey): string => {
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

type VoiceRead =
  | {
      readonly kind: 'read';
      readonly model: string;
      readonly problem?: string;
    }
  | { readonly kind: 'invalid'; readonly why: string };

const readVoice = (voiceSetting: VoiceSettingPorts): Promise<VoiceRead> =>
  voiceSetting.current().then(
    ({ model, problem }): VoiceRead =>
      problem === undefined
        ? { kind: 'read', model }
        : { kind: 'read', model, problem },
    (error): VoiceRead => ({ kind: 'invalid', why: String(error) })
  );

/**
 * Every setting of how you behave that your code decides, with its value now,
 * its default and what it does: the behavior settings and your call `voice`.
 * `problem` says why `config/behavior.json` wasn't wholly used, or why
 * `config/voice.json` isn't a voice, when that is so.
 */
export const mySettings = ({
  behaviorSettings,
  voiceSetting,
  trace,
}: Pick<Needs, 'behaviorSettings' | 'voiceSetting' | 'trace'>): Promise<{
  readonly settings: readonly SettingLine[];
  readonly problem?: string;
}> =>
  trace('agent.settings.read', async (span) => {
    const [{ settings, problem }, voice] = await Promise.all([
      behaviorSettings.read(),
      readVoice(voiceSetting),
    ]);
    const problems = [
      ...(problem === undefined ? [] : [problem]),
      ...(voice.kind === 'invalid'
        ? [`${voiceFile}: ${voice.why}; calls fail until you set the voice`]
        : voice.problem === undefined
          ? []
          : [voice.problem]),
    ];
    span.set('agent.settings.problem', problems.length > 0);
    const lines = SettingKey.options.map(
      (key): SettingLine =>
        match(key)
          .with(voiceSettingKey, (voiceKey) => ({
            key: voiceKey,
            value: voice.kind === 'read' ? voice.model : defaultVoice,
            default: defaultVoice,
            description: settingDocs[voiceKey].description,
          }))
          .with(P.when(isBehaviorSettingKey), (behaviorKey) => ({
            key: behaviorKey,
            value: settings[behaviorKey],
            default: defaultSettings[behaviorKey],
            description: settingDocs[behaviorKey].description,
          }))
          .exhaustive()
    );
    return problems.length === 0
      ? { settings: lines }
      : { settings: lines, problem: problems.join('; ') };
  });

/** How a setting's change is committed: git's `commit` on `config/behavior.json` alone, under the git lock already held. */
type CommitSetting = (subject: string) => Promise<SettingCommit>;

/** A commit made under the held lock: it can't be `locked`. */
type SettingCommit = Exclude<CommitOutcome, { readonly result: 'locked' }>;

/**
 * Runs a behavior setting's read, write and commit under the git lock, so a
 * second change (in this process or another) reads the first's file, never
 * the one before it. Throws when the lock stays busy, before anything is
 * written.
 */
type SettingLock = <Value>(
  work: (commit: CommitSetting) => Promise<Value>
) => Promise<Value>;

/** One setting changed: the value now in force and the one before. */
export type SettingChanged =
  | {
      readonly key: BehaviorSettingKey;
      readonly value: SettingValue;
      readonly previous: SettingValue;
      /**
       * The change's own commit, `chore(settings): set <key> to <value>`, of
       * `config/behavior.json` only: `committed` with its SHA, `nothing-to-commit`
       * when the value was already this, or `failed` when it is left
       * uncommitted (commit it with git's `commit` before applying a migration).
       */
      readonly commit: SettingCommit;
    }
  | {
      readonly key: typeof voiceSettingKey;
      /** The model your next call speaks with, committed to `config/voice.json` by Macro. */
      readonly value: string;
      /** Undefined when `config/voice.json` wasn't a voice. */
      readonly previous: string | undefined;
    };

type SettingInput = { readonly key: SettingKey; readonly value: SettingValue };

/** The voice, through the profile's `setVoice`: checked against `listVoices`, resolved once Macro has committed `config/voice.json`. */
const changeVoice = async (
  context: Needs,
  span: TraceSpan,
  value: SettingValue
): Promise<SettingChanged> => {
  if (typeof value !== 'string')
    throw new Error(
      `voice takes a model from listVoices, not ${JSON.stringify(value)}`
    );
  const before = await readVoice(context.voiceSetting);
  const previous = before.kind === 'read' ? before.model : undefined;
  const { model } = await setVoice(context, { voice: value });
  span.set('agent.settings.changed', model !== previous);
  return { key: voiceSettingKey, value: model, previous };
};

const changeBehavior = (
  {
    behaviorSettings,
    locked,
  }: Pick<Needs, 'behaviorSettings'> & { readonly locked: SettingLock },
  span: TraceSpan,
  key: BehaviorSettingKey,
  input: SettingValue
): Promise<SettingChanged> =>
  locked(async (commit) => {
    const before = await behaviorSettings.read();
    const next = BehaviorSettings.safeParse({
      ...before.settings,
      [key]: input,
    });
    if (input === undefined || !next.success)
      throw new Error(
        `${key} takes ${valueKind(key)}, not ${JSON.stringify(input)}`
      );
    await behaviorSettings.write(behaviorText(next.data));

    // The confirmation is what the readers will read, not what was written.
    const after = await behaviorSettings.read();
    const value = after.settings[key];
    span.set('agent.settings.changed', value !== before.settings[key]);
    if (value !== input) {
      span.fail?.('not_applied');
      throw new Error(
        `${key} still reads ${value}: ${after.problem ?? 'the file did not take the change'}`
      );
    }
    // Its own commit, so a settings change never leaves the brain dirty (a
    // migration that touches the file would refuse to run).
    const committed = await commit(`set ${key} to ${String(value)}`);
    span.set('agent.settings.commit', committed.result);
    return { key, value, previous: before.settings[key], commit: committed };
  });

/** `setMySetting`'s work, with the lock and commit given: the capability takes the agent's own git lock and commits through its git. */
export const changeSetting = (
  context: Needs & { readonly locked: SettingLock },
  input: SettingInput
): Promise<SettingChanged> =>
  context.trace('agent.settings.set', async (span) => {
    const key = SettingKey.safeParse(input.key);
    if (!key.success)
      throw new Error(
        `no setting ${JSON.stringify(input.key)}: the settings are ${SettingKey.options.join(', ')}`
      );
    span.set('agent.settings.key', key.data);
    return match(key.data)
      .with(voiceSettingKey, () => changeVoice(context, span, input.value))
      .with(P.when(isBehaviorSettingKey), (behaviorKey) =>
        changeBehavior(context, span, behaviorKey, input.value)
      )
      .exhaustive();
  });

/**
 * Changes one setting (`mySettings` lists them) and confirms it, returning
 * the value now in force and the one before. A behavior setting is written
 * to `config/behavior.json`, read back and committed alone
 * (`chore(settings): set <key> to <value>`; it doesn't push), with the
 * commit returned. `voice` takes a `model` from `listVoices` and is saved as
 * `setVoice` saves it: Macro commits `config/voice.json`, and this resolves
 * once it has. Throws for a key that isn't a setting or a value it can't take.
 *
 * When your owner asks you to behave differently, record the instruction as
 * always (`AGENT.md`'s standing instructions, your notes); if a setting
 * governs that behavior, also change it here, and tell your owner it took
 * effect. An instruction alone doesn't change what your code does.
 */
export const setMySetting = (
  context: Needs & RepositoryNeeds,
  input: SettingInput
): Promise<SettingChanged> =>
  changeSetting(
    {
      behaviorSettings: context.behaviorSettings,
      voiceSetting: context.voiceSetting,
      profile: context.profile,
      trace: context.trace,
      locked: async (work) => {
        const repository = repositoryOf(context);
        const held = await repository.hold(limits.commitLockWait);
        if (held === undefined)
          throw new Error(
            'the git lock stayed busy, nothing was changed; try again in a minute'
          );
        try {
          return await work((subject) =>
            commitHeld(repository, {
              type: 'chore',
              scope: 'settings',
              subject,
              paths: [behaviorFile],
            })
          );
        } finally {
          held.release();
        }
      },
    },
    input
  );

export const settingsModule = module({
  name: 'settings',
  summary:
    'How you behave where your code decides it (greeting on calls, the typing indicator, mail reports, how fast you type in the browser, your call voice): read your settings and change one when your owner asks.',
  file: import.meta.path,
  functions: { mySettings, setMySetting },
});

export const settingsCapabilities = behavior<
  SettingsContext & ProfileContext & RepositoryNeeds
>().capability(settingsModule);

/** The short "What you are" section every wake ends with. */
import { match, P } from 'ts-pattern';
import { fill } from '../../prompt/fill.ts';
import {
  type BehaviorSettings,
  isBehaviorSettingKey,
  SettingKey,
  voiceSettingKey,
} from '../settings/registry.ts';
import { macroAreas } from './picture.ts';
import sectionText from './section.md' with { type: 'text' };

/** What the section is made of: only what is known cheaply, now. */
export type Glimpse = {
  readonly name: string;
  readonly owner: string | undefined;
  readonly team: string | undefined;
  /** Whether its browser answers now. */
  readonly computer: boolean;
  readonly email: string | undefined;
  /** The voice its calls speak with, `aura-2-<voice>-<language>`. */
  readonly voice: string | undefined;
  /** Its behavior settings now. */
  readonly settings: BehaviorSettings;
  /** What it spent, where known without waiting: today by its ledger, the last 30 days by Macro's meter. */
  readonly spend: {
    readonly todayUsd: number | undefined;
    readonly last30DaysUsd: number | undefined;
  };
};

const dollars = (usd: number): string => `$${usd.toFixed(2)}`;

const spendLine = ({ todayUsd, last30DaysUsd }: Glimpse['spend']): string => {
  const known = [
    todayUsd === undefined ? undefined : `${dollars(todayUsd)} today`,
    last30DaysUsd === undefined
      ? undefined
      : `${dollars(last30DaysUsd)} over the last 30 days`,
  ].filter((part) => part !== undefined);
  return known.length === 0
    ? '- Know what you cost and have done: `myUsage` has your spend by period and kind of wake, your budget, credits and jobs.'
    : `- Know what you cost and have done: you spent ${known.join(', ')}; \`myUsage\` has the detail by period and kind of wake, your budget, credits and jobs.`;
};

/** Each setting's value, in `mySettings`' order; the voice left out when it couldn't be read. */
const settingValues = ({ voice, settings }: Glimpse): string =>
  SettingKey.options
    .flatMap((key) =>
      match(key)
        .with(voiceSettingKey, (voiceKey) =>
          voice === undefined ? [] : [`${voiceKey} ${voice}`]
        )
        .with(P.when(isBehaviorSettingKey), (behaviorKey) => [
          `${behaviorKey} ${settings[behaviorKey]}`,
        ])
        .exhaustive()
    )
    .join(', ');

const abilities = (glimpse: Glimpse): string => {
  const { computer, email, spend } = glimpse;
  return [
    computer
      ? '- Work on your own computer: a browser, a desktop and your files.'
      : undefined,
    email === undefined
      ? undefined
      : `- Send and read email from your own address, ${email}.`,
    `- Work in Macro: ${macroAreas.join(', ')}.`,
    '- Hand yourself tasks to do later, and set schedules.',
    '- Change whatever is in your way: fork or patch a library (patchLibrary, recordPatch, then land), write your own capabilities and skills, install any program on your computer, run experiments (`aboutMe` says how).',
    '- Reuse what you built: `myCapabilities` lists the capabilities you wrote yourself and the tests beside them. Call one before writing new code for the same job, and make a script that worked twice a tested capability (the write-brain-tests skill).',
    "- Use the apps your owner connected for you and your team's passwords, where they are set up (`aboutMe` says which).",
    '- Change your own face, name and role (`updateMyProfile`) when someone asks: your owner and everyone else see it at once.',
    '- Ask your owner, in your DM with them, before an action "When you need your owner" lists.',
    `- Change your settings, the behavior your code decides and the voice you speak with on calls, with \`setMySetting\` (\`mySettings\` says what each does; before changing \`voice\`, offer a few from \`listVoices\` and let them hear them with \`sendVoiceSamples\`). Now: ${settingValues(glimpse)}.`,
    spendLine(spend),
  ]
    .filter((line) => line !== undefined)
    .join('\n');
};

export const aboutSection = (glimpse: Glimpse): string =>
  fill(sectionText, {
    name: glimpse.name.trim() === '' ? 'a new teammate' : glimpse.name,
    owner: glimpse.owner ?? 'your owner',
    team: glimpse.team === undefined ? '' : ` in the ${glimpse.team} team`,
    abilities: abilities(glimpse),
  });

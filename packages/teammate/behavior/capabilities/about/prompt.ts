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
  const { computer, email } = glimpse;
  return [
    computer
      ? '- Work on your own computer: a browser, a desktop and your files.'
      : undefined,
    email === undefined
      ? undefined
      : `- Send and read email from your own address, ${email}.`,
    `- Work in Macro: ${macroAreas.join(', ')}.`,
    '- Hand yourself tasks to do later, and set schedules.',
    '- Patch a bug in a library you run on: patchLibrary, recordPatch, then land.',
    "- Use the apps your owner connected for you and your team's passwords, where they are set up (`aboutMe` says which).",
    '- Change your own face, name and role (`updateMyProfile`) when someone asks: your owner and everyone else see it at once.',
    "- Ask your owner, in your DM with them, before spending money, posting in public outside your team, writing first to someone outside your team or deleting what isn't yours alone.",
    `- Change your settings, the behavior your code decides and the voice you speak with on calls, with \`setMySetting\` (\`mySettings\` says what each does; before changing \`voice\`, offer a few from \`listVoices\` and let them hear them with \`sendVoiceSamples\`). Now: ${settingValues(glimpse)}.`,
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

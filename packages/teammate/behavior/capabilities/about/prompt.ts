/** The short "What you are" section every wake ends with. */
import { fill } from '../../prompt/fill.ts';
import { type BehaviorSettings, SettingKey } from '../settings/registry.ts';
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

const settingValues = (settings: BehaviorSettings): string =>
  SettingKey.options.map((key) => `${key} ${settings[key]}`).join(', ');

const abilities = ({ computer, email, voice, settings }: Glimpse): string =>
  [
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
    voice === undefined
      ? '- Change the voice you speak with on calls (`listVoices`, `setVoice`) when someone asks, letting them hear a few first (`sendVoiceSamples`); your next call uses it.'
      : `- Change the voice you speak with on calls, now ${voice} (\`listVoices\`, \`setVoice\`), when someone asks, letting them hear a few first (\`sendVoiceSamples\`); your next call uses it.`,
    '- Ask your owner, in your DM with them, when something is theirs to decide.',
    `- Change your settings, the behavior your code decides, with \`setMySetting\` (\`mySettings\` says what each does). Now: ${settingValues(settings)}.`,
  ]
    .filter((line) => line !== undefined)
    .join('\n');

export const aboutSection = (glimpse: Glimpse): string =>
  fill(sectionText, {
    name: glimpse.name.trim() === '' ? 'a new teammate' : glimpse.name,
    owner: glimpse.owner ?? 'your owner',
    team: glimpse.team === undefined ? '' : ` in the ${glimpse.team} team`,
    abilities: abilities(glimpse),
  });

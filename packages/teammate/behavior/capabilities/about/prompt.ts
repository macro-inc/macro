/** The short "What you are" section every wake ends with. */
import { fill } from '../../prompt/fill.ts';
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
};

const abilities = ({ computer, email }: Glimpse): string =>
  [
    computer
      ? '- Work on your own computer: a browser, a desktop and your files.'
      : undefined,
    email === undefined
      ? undefined
      : `- Send and read email from your own address, ${email}.`,
    `- Work in Macro: ${macroAreas.join(', ')}.`,
    '- Hand yourself tasks to do later, and set schedules.',
    "- Use the apps your owner connected for you and your team's passwords, where they are set up (`aboutMe` says which).",
    "- Ask your owner, in your DM with them, before spending money, posting in public outside your team, writing first to someone outside your team or deleting what isn't yours alone.",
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

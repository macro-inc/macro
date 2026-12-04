/**
 * Identity: who the agent is, as its owner told it. One markdown file in its
 * memory, which the agent writes whole and is shown on every wake. Until it
 * has written one, what its owner said when inviting it (the repository's
 * `config/persona.json`, data written at Create) stands in.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { fill } from '../../prompt/fill.ts';
import seeded from './seeded.md' with { type: 'text' };
import seededJob from './seeded-job.md' with { type: 'text' };
import seededPersonality from './seeded-personality.md' with { type: 'text' };
import seededStyle from './seeded-style.md' with { type: 'text' };
import seededVoice from './seeded-voice.md' with { type: 'text' };

/** The state directory the identity lives in. */
export const owner = 'identity';
const identityFile = 'identity.md';
const configDirectory = 'config';
const personaFile = 'persona.json';

/** The little of the context identity needs, so a test can give it a fake. */
export type Needs = {
  readonly state: Pick<Base['state'], 'memory'>;
  readonly disk: Pick<Base['disk'], 'read' | 'write'>;
  readonly join: Base['join'];
  readonly config: {
    readonly root: string;
    readonly identity: Pick<Base['config']['identity'], 'name'>;
  };
};

/**
 * What the owner said about the agent when inviting it, as Create wrote it,
 * and how it has grown since: plain fields, worded by the packaged identity
 * section, so the prose stays in the package.
 */
export const Persona = z.object({
  jobDescription: z.string(),
  personality: z.string(),
  /** How it sounds: "short and plain; no exclamation marks". */
  voice: z.string().optional(),
  /** How it works: "says what it will do before doing it". */
  style: z.string().optional(),
});
export type Persona = z.infer<typeof Persona>;

const file = ({ state, join }: Pick<Needs, 'state' | 'join'>): string =>
  join(state.memory(owner), identityFile);

/** The invite's description, in the agent's own voice; undefined when it said nothing. */
export const describedBy = (
  name: string,
  { jobDescription, personality, voice, style }: Persona
): string | undefined => {
  const job = jobDescription.trim();
  const manner = personality.trim();
  const sound = voice?.trim() ?? '';
  const way = style?.trim() ?? '';
  if (job === '' && manner === '' && sound === '' && way === '')
    return undefined;
  return fill(seeded, {
    name: name.trim(),
    job: job === '' ? '' : fill(seededJob, { job }),
    personality: [
      manner === '' ? '' : fill(seededPersonality, { personality: manner }),
      sound === '' ? '' : fill(seededVoice, { voice: sound }),
      way === '' ? '' : fill(seededStyle, { style: way }),
    ].join(''),
  });
};

/** The repository's `config/persona.json`, if it has one. */
export const readPersona = async (
  context: Pick<Needs, 'disk' | 'join' | 'config'>
): Promise<Persona | undefined> => {
  const text = await context.disk.read(
    context.join(context.config.root, configDirectory, personaFile)
  );
  return text === undefined ? undefined : Persona.parse(JSON.parse(text));
};

const persona = async (context: Needs): Promise<string | undefined> => {
  const found = await readPersona(context);
  return found === undefined
    ? undefined
    : describedBy(context.config.identity.name, found);
};

/**
 * Who you are: what you have written, or until then what your owner said
 * when they invited you; undefined if neither says anything. It is already in
 * your system prompt on every wake: read it here only from a script.
 */
export const readIdentity = async (
  context: Needs
): Promise<string | undefined> => {
  const text = (await context.disk.read(file(context)))?.trim();
  return text === undefined || text === '' ? persona(context) : text;
};

/**
 * Writes who you are, replacing what was there.
 *
 * `markdown` is the whole of it, in your own words: your name, your purpose,
 * how you talk, what you care about, what you never do, the people you work
 * with. Only what your owner told you, or agreed to when you proposed it:
 * never a character you made up. The exception is your profile, the facts
 * a sign-up form asks of a person (a last name, birthday, gender, city):
 * those you choose yourself when a form first asks, and keep here under
 * "Profile". Read what is there first and keep what is still true. It is
 * shown to you on every wake from the next one on.
 */
export const writeIdentity = async (
  context: Needs,
  { markdown }: { readonly markdown: string }
): Promise<void> => {
  const text = markdown.trim();
  if (text === '') throw new Error('markdown: empty identity');
  await context.disk.write(file(context), `${text}\n`);
};

export const identityModule = module({
  name: 'identity',
  summary:
    'Who you are, as your owner told you: read it, and rewrite it as you learn more.',
  file: import.meta.path,
  functions: { readIdentity, writeIdentity },
});

export const identityCapabilities = behavior<Base>().capability(identityModule);

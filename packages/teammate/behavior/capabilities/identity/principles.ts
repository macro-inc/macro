/**
 * Guiding principles: the teammate's own short set of values and working
 * principles (how it decides, what it puts first, how it treats people),
 * in its repository's `PRINCIPLES.md`. They come right after the packaged
 * base rules in every wake's and call's charter, and yield to them. Until
 * the teammate writes its own, a starter set worded from its persona
 * stands in: Create writes no prose.
 */
import { fill } from '../../prompt/fill.ts';
import { type Needs, type Persona, readPersona } from './index.ts';
import starter from './principles-starter.md' with { type: 'text' };

export const principlesFile = 'PRINCIPLES.md';
/** The most words the file may have. */
export const mostWords = 300;
/** How many bullets the file has: at least a few, never a rulebook. */
export const fewestBullets = 5;
export const mostBullets = 12;

/** The starter set, with the invite's job as its first bullet when it gave one. */
export const starterPrinciples = (persona: Persona | undefined): string => {
  const job = persona?.jobDescription.trim() ?? '';
  return fill(starter, {
    job: job === '' ? '' : `- What I'm here for: ${job.replace(/\s+/g, ' ')}\n`,
  });
};

/** What is wrong with principles as written: too long, too few or too many bullets. Empty when they are fine. */
export const principlesProblems = (text: string): readonly string[] => {
  const words = text.split(/\s+/).filter((word) => word !== '').length;
  const bullets = text
    .split('\n')
    .filter((line) => /^\s*[-*]\s+\S/.test(line)).length;
  return [
    ...(words > mostWords ? [`${words} words; at most ${mostWords}`] : []),
    ...(bullets < fewestBullets || bullets > mostBullets
      ? [`${bullets} bullets; ${fewestBullets} to ${mostBullets}`]
      : []),
  ];
};

/**
 * The guiding principles for the charter: `PRINCIPLES.md`, or until the
 * teammate writes one, the starter set from its persona.
 */
export const readPrinciples = async (
  context: Pick<Needs, 'disk' | 'join' | 'config'>
): Promise<string> => {
  const text = (
    await context.disk.read(context.join(context.config.root, principlesFile))
  )?.trim();
  if (text !== undefined && text !== '') return text;
  // A persona that can't be read words no job into the starter set, rather
  // than stopping the teammate's start or a call: the persona is only the
  // starter's first bullet, and the identity section shows what is wrong.
  const persona = await readPersona(context).catch(() => undefined);
  return starterPrinciples(persona);
};

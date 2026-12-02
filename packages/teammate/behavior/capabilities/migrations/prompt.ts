import { fill } from '../../prompt/fill.ts';
import askNowText from './ask-now.md' with { type: 'text' };
import askedText from './asked.md' with { type: 'text' };
import availableText from './available.md' with { type: 'text' };
import decideYourselfText from './decide-yourself.md' with { type: 'text' };
import irreversibleText from './irreversible.md' with { type: 'text' };
import itemText from './item.md' with { type: 'text' };
import { folderOf } from './manifest.ts';
import type { Available, Pending } from './pending.ts';
import reversibleText from './reversible.md' with { type: 'text' };

const how = (pending: Pending): string => {
  if (!pending.askOwner) return fill(decideYourselfText);
  if (pending.askOwnerNow || pending.askedOwnerAt === undefined)
    return fill(askNowText);
  return fill(askedText, { askedOwnerAt: pending.askedOwnerAt });
};

const item = (pending: Pending): string =>
  fill(itemText, {
    folder: folderOf(pending.number),
    title: pending.title,
    how: how(pending),
    number: String(pending.number),
    why: pending.why,
    touches: pending.touches.map((path) => `\`${path}\``).join(', '),
    reversible: fill(pending.reversible ? reversibleText : irreversibleText),
    path: pending.path,
    ownerMessage: pending.ownerMessage
      .trim()
      .split('\n')
      .map((line) => `> ${line}`.trimEnd())
      .join('\n'),
  });

/** The request pending migrations wake the agent with. */
export const availablePrompt = ({ pending }: Available): string =>
  fill(availableText, { migrations: pending.map(item).join('\n\n') });

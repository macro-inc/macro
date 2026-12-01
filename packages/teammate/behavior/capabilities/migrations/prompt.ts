import type { Requested } from '../../events/sources/migrations.ts';
import { fill } from '../../prompt/fill.ts';
import askOwnerText from './ask-owner.md' with { type: 'text' };
import decideYourselfText from './decide-yourself.md' with { type: 'text' };
import { folderOf } from './manifest.ts';
import requestedText from './requested.md' with { type: 'text' };

/** The request a migration Macro asked for wakes the agent with. */
export const requestedPrompt = (requested: Requested): string =>
  fill(requestedText, {
    folder: folderOf(requested.number),
    title: requested.title,
    why: requested.why,
    touches: requested.touches.map((path) => `\`${path}\``).join(', '),
    path: requested.path,
    ask: fill(requested.askOwner ? askOwnerText : decideYourselfText),
    number: String(requested.number),
  });

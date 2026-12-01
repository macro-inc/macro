import { charterFile, settingsFile } from '../../context/config.ts';
import { fill } from '../../prompt/fill.ts';
import {
  bashCommand,
  editedFile,
  type Guard,
  type ToolCall,
} from '../guard.ts';
import { ownerBehind } from '../origin.ts';
import reasonText from './owner-files.md' with { type: 'text' };
import { basename } from './path.ts';

/**
 * Only the owner changes the agent's standing instructions (`AGENT.md`) and
 * who it is in Macro (`agent.json`). A run may write them only when the
 * owner woke it, or it is work the owner handed over; any other run is
 * refused, so text it read can't make itself a standing instruction. It is
 * a guard, not an approval: nothing waits. It matches text, so it catches
 * the plain ways and mistakes, not code written to hide a write. A session
 * outside the agent's process (no origin) isn't held to it.
 */
export const ownerFilesReason = fill(reasonText, {
  charter: charterFile,
  settings: settingsFile,
});

const owned = new Set([charterFile, settingsFile]);
const escaped = (name: string): string =>
  name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
/** One of the files, as a word of a command: after a space, a path, a quote, `=` or a redirection. */
const mentioned = new RegExp(
  `(?:^|[\\s/'"=<>|;&])(?:${[...owned].map(escaped).join('|')})\\b`
);
/** A shell command that writes, moves or deletes a file. */
const writes =
  /(?:>|\btee\b|\bsed\s+(?:-\w*\s+)*-i|\bperl\s+(?:-\w*\s+)*-i|\bmv\b|\bcp\b|\brm\b|\btruncate\b|\binstall\b|\bdd\b|\bgit\s+(?:checkout|restore|apply|am|mv|rm)\b|\bpatch\b)/;

/** Why this call is refused, or undefined if it may go ahead. */
export const touchesOwnerFiles = (call: ToolCall): string | undefined => {
  if (call.origin === undefined || ownerBehind(call.origin)) return undefined;
  const file = editedFile(call);
  if (file !== undefined)
    return owned.has(basename(file)) ? ownerFilesReason : undefined;
  const command = bashCommand(call);
  if (command === undefined) return undefined;
  return mentioned.test(command) && writes.test(command)
    ? ownerFilesReason
    : undefined;
};

export const ownerFiles: Guard = {
  name: 'owner-files',
  check: touchesOwnerFiles,
};

import { charterFile, settingsFile } from '../../context/config.ts';
import { fill } from '../../prompt/fill.ts';
import {
  bashCommand,
  editedFile,
  type Guard,
  scriptTool,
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
 * a guard, not an approval: nothing waits. It matches text (an edit's
 * path, a shell command, a script's source), so it catches the plain ways
 * and mistakes, not code written to hide a write. A call with no origin
 * (outside any wake) isn't held to it.
 */
export const ownerFilesReason = fill(reasonText, {
  charter: charterFile,
  settings: settingsFile,
});

const owned = new Set([charterFile, settingsFile]);
const escaped = (name: string): string =>
  name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const names = [...owned].map(escaped).join('|');
/** The end of a file name: not `AGENT.md.bak`. */
const nameEnd = '(?![\\w.-])';
/** One of the files, as a word of a command: after a space, a path, a quote, `=` or a redirection. */
const mentioned = new RegExp(`(?:^|[\\s/'"=<>|;&])(?:${names})${nameEnd}`);
/** A redirection into one of the files: `> AGENT.md`, `>>"./agent.json"`, `>| AGENT.md`. */
const redirected = new RegExp(
  `>{1,2}\\|?\\s*['"]?[^\\s'";&|]*(?:${names})${nameEnd}`
);
/** A copy onto one of the files: it is the copy's last word (a move is a write either way). */
const copiedOnto = new RegExp(
  `\\b(?:cp|install)\\b[^;&|\\n]*\\s['"]?[^\\s'";&|]*(?:${names})['"]?(?=\\s*(?:$|[;&|\\n)]|\\d*[<>]))`
);
/** A shell command that writes, moves, links or deletes a file it names, or downloads onto it. */
const writes =
  /(?:\btee\b|\bln\b|\bcurl\b|\bwget\b|\bsed\s+(?:-\w*\s+)*-i|\bperl\s+(?:-\w*\s+)*-i|\bmv\b|\brm\b|\btruncate\b|\bdd\b|\bgit\s+(?:checkout|restore|apply|am|mv|rm|reset|stash|pull|merge)\b|\bpatch\b)/;
/** A script call that writes, moves or deletes a file. */
const scriptWrites =
  /\b(?:write|writeFile|writeJson|append|appendFile|rename|remove|rm|unlink|copyFile|cp)\b/;

/** The source a `RunCapabilityScript` call runs, if this is one. */
const scriptSource = ({ tool, input }: ToolCall): string | undefined =>
  tool === scriptTool &&
  typeof input === 'object' &&
  input !== null &&
  'source' in input &&
  typeof input.source === 'string'
    ? input.source
    : undefined;

/** Why this call is refused, or undefined if it may go ahead. */
export const touchesOwnerFiles = (call: ToolCall): string | undefined => {
  if (call.origin === undefined || ownerBehind(call.origin)) return undefined;
  const file = editedFile(call);
  if (file !== undefined)
    return owned.has(basename(file)) ? ownerFilesReason : undefined;
  const command = bashCommand(call);
  if (command !== undefined)
    return redirected.test(command) ||
      copiedOnto.test(command) ||
      (mentioned.test(command) && writes.test(command))
      ? ownerFilesReason
      : undefined;
  const source = scriptSource(call);
  if (source !== undefined)
    return mentioned.test(source) && scriptWrites.test(source)
      ? ownerFilesReason
      : undefined;
  return undefined;
};

export const ownerFiles: Guard = {
  name: 'owner-files',
  check: touchesOwnerFiles,
};

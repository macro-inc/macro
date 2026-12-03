import {
  bashCommand,
  editedFile,
  type Guard,
  type ToolCall,
} from '../guard.ts';

/**
 * The state only this package writes: the live and committed session files,
 * the job digests and the blobs taken out of transcripts. The model may read
 * them, never write them: a session has one writer, and a transcript or a
 * digest that the model could edit would no longer be a record.
 */
export const libraryState = [
  'state/run/sessions/',
  'state/private/sessions/',
  'state/jobs/',
  'state/log/blobs/',
] as const;

export const libraryStateReason =
  'Your sessions, job digests and transcripts are kept by your runtime, not by you: read them with your read tool, never write, move or delete them, and keep them out of shell commands. Report on a job with its capability instead.';

const touches = (text: string): boolean =>
  libraryState.some((path) => text.includes(path));

/** Why this call is refused, or undefined if it leaves the library's state alone. */
export const writesLibraryState = (call: ToolCall): string | undefined => {
  const file = editedFile(call);
  if (file !== undefined) return touches(file) ? libraryStateReason : undefined;
  const command = bashCommand(call);
  return command !== undefined && touches(command)
    ? libraryStateReason
    : undefined;
};

export const libraryStateGuard: Guard = {
  name: 'library-state',
  check: writesLibraryState,
};

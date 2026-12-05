/**
 * The tool host's wire: newline-delimited JSON on its stdin and stdout. The
 * teammate's process sends a request with an id; the host answers it with
 * `data` chunks (a command's output) and then one `exit`, `ok` or `error`.
 * Bytes travel as base64. `cancel` stops a running command by its id.
 */
import { z } from 'zod';

export const HostRequest = z.discriminatedUnion('op', [
  z.object({
    id: z.number(),
    op: z.literal('exec'),
    command: z.string(),
    cwd: z.string(),
    timeoutSeconds: z.number().positive().optional(),
  }),
  z.object({ id: z.number(), op: z.literal('cancel'), target: z.number() }),
  z.object({ id: z.number(), op: z.literal('read'), path: z.string() }),
  z.object({
    id: z.number(),
    op: z.literal('access'),
    path: z.string(),
    write: z.boolean(),
  }),
  z.object({
    id: z.number(),
    op: z.literal('write'),
    path: z.string(),
    content: z.string(),
  }),
  z.object({ id: z.number(), op: z.literal('mkdir'), path: z.string() }),
]);
export type HostRequest = z.infer<typeof HostRequest>;

export const HostReply = z.discriminatedUnion('kind', [
  z.object({ id: z.number(), kind: z.literal('data'), base64: z.string() }),
  z.object({
    id: z.number(),
    kind: z.literal('exit'),
    code: z.number().nullable(),
    /** Killed at its timeout. */
    timedOut: z.boolean(),
  }),
  z.object({
    id: z.number(),
    kind: z.literal('ok'),
    base64: z.string().optional(),
  }),
  z.object({ id: z.number(), kind: z.literal('error'), message: z.string() }),
]);
export type HostReply = z.infer<typeof HostReply>;

/** One message as a line on the wire. */
export const line = (message: HostRequest | HostReply): string =>
  `${JSON.stringify(message)}\n`;

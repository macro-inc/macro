/**
 * What happens to the agent's computer that it didn't do itself: a person
 * takes over its screen and hands it back (from the harness), the CAPTCHA
 * solver borrows its browser (from its own solves), and its browser opens a
 * dialog, a tab or a download (Browser v2). One type, so every run is told
 * the same way, as a note.
 */
import { z } from 'zod';
import { fill } from '../../prompt/fill.ts';
import { untrusted } from '../browser/browse.ts';
import browserDialog from './browser-dialog.md' with { type: 'text' };
import browserDownload from './browser-download.md' with { type: 'text' };
import browserTab from './browser-tab.md' with { type: 'text' };
import handBack from './hand-back.md' with { type: 'text' };
import handBackNote from './hand-back-note.md' with { type: 'text' };
import solverEnded from './solver-ended.md' with { type: 'text' };
import solverStarted from './solver-started.md' with { type: 'text' };
import someoneText from './someone.md' with { type: 'text' };
import takeOver from './take-over.md' with { type: 'text' };
import whyDisconnected from './why-disconnected.md' with { type: 'text' };
import whyIdle from './why-idle.md' with { type: 'text' };
import whyLapsed from './why-lapsed.md' with { type: 'text' };

/** How a hand-back came about: the person pressed it, they went idle, their view closed, or their lease ran out. */
export const HandBackReason = z.enum([
  'handBack',
  'idle',
  'disconnected',
  'lapsed',
]);

export const ComputerEvent = z.discriminatedUnion('name', [
  z.object({
    name: z.literal('computer.screen.takeOver'),
    driverName: z.string().nullish(),
    startedAt: z.string(),
  }),
  z.object({
    name: z.literal('computer.screen.handBack'),
    driverName: z.string().nullish(),
    startedAt: z.string(),
    endedAt: z.string().nullish(),
    note: z.string().nullish(),
    // A reason this runtime doesn't know yet reads as no reason.
    reason: HandBackReason.nullish().catch(undefined),
  }),
  z.object({
    name: z.literal('computer.solver.started'),
    solveId: z.string(),
    at: z.string(),
  }),
  z.object({
    name: z.literal('computer.solver.ended'),
    solveId: z.string(),
    at: z.string(),
    outcome: z.string(),
  }),
  z.object({
    name: z.literal('computer.browser.dialog'),
    type: z.string(),
    message: z.string(),
  }),
  z.object({
    name: z.literal('computer.browser.tab'),
    change: z.enum(['opened', 'closed']),
    url: z.string(),
  }),
  z.object({
    name: z.literal('computer.browser.download'),
    change: z.enum(['saved', 'canceled', 'failed']),
    /** The file's name. */
    file: z.string(),
    path: z.string().optional(),
  }),
]);
export type ComputerEvent = z.infer<typeof ComputerEvent>;

const someone = (name: string | null | undefined): string =>
  name === undefined || name === null || name.trim() === ''
    ? fill(someoneText)
    : name;

/** Why a hand-back came, as a few words after its time; a plain hand-back says nothing. */
const whyText: Readonly<
  Record<z.infer<typeof HandBackReason>, string | undefined>
> = {
  handBack: undefined,
  idle: whyIdle,
  disconnected: whyDisconnected,
  lapsed: whyLapsed,
};

const why = (reason: z.infer<typeof HandBackReason> | null | undefined) => {
  const text =
    reason === undefined || reason === null ? undefined : whyText[reason];
  return text === undefined ? '' : ` (${fill(text)})`;
};

const noteText = (note: string | null | undefined): string =>
  note === undefined || note === null || note.trim() === ''
    ? ''
    : `\n\n${fill(handBackNote, { note })}`;

/** An event as a run reads it. */
export const renderEvent = (event: ComputerEvent): string => {
  if (event.name === 'computer.screen.takeOver')
    return fill(takeOver, {
      driver: someone(event.driverName),
      at: event.startedAt,
    });
  if (event.name === 'computer.screen.handBack')
    return fill(handBack, {
      driver: someone(event.driverName),
      at: event.endedAt ?? event.startedAt,
      why: why(event.reason),
      note: noteText(event.note),
    });
  if (event.name === 'computer.solver.started')
    return fill(solverStarted, { at: event.at });
  if (event.name === 'computer.solver.ended')
    return fill(solverEnded, { at: event.at, outcome: event.outcome });
  if (event.name === 'computer.browser.dialog')
    return fill(browserDialog, {
      type: event.type,
      message: untrusted(event.message),
    });
  if (event.name === 'computer.browser.tab')
    return fill(browserTab, {
      change: event.change,
      url: untrusted(event.url),
    });
  if (event.name === 'computer.browser.download')
    return fill(browserDownload, {
      change: event.change,
      name: event.file,
      path: event.path === undefined ? '' : ` (${event.path})`,
    });
  // A new kind of event doesn't type-check until it reads as something.
  const unread: never = event;
  return unread;
};

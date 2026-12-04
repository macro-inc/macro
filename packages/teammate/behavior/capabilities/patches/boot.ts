/**
 * What the agent hears about its patches: the heartbeat's `## Your
 * patches` section when one needs it, and the request it is woken with
 * after an update. Both are built from this boot's status alone.
 */
import { fill } from '../../prompt/fill.ts';
import { patched } from './overlay.ts';
import type { BootPatches, PatchOutcome, PatchStatus } from './records.ts';
import sectionText from './section.md' with { type: 'text' };
import verifyText from './verify.md' with { type: 'text' };

/** One line per patch: package, the version it was written against, what became of it. */
export const outcomeLine = ({
  package: name,
  version,
  installed,
  status,
  reason,
}: PatchOutcome): string =>
  `- ${name}@${version}: ${status}${
    installed !== undefined && installed !== version ? ` on ${installed}` : ''
  }${reason === undefined ? '' : ` (${reason})`}`;

/** Whether a patch needs the agent: anything but one that applied. */
const needsAgent = (status: PatchStatus): boolean => !patched(status);

/** The heartbeat's section: empty when every patch applied. */
export const patchesSection = (booted: BootPatches | undefined): string => {
  if (booted === undefined) return '';
  const lines = [
    ...(booted.problem === undefined ? [] : [`- ${booted.problem}`]),
    ...booted.patches
      .filter(({ status }) => needsAgent(status))
      .map(outcomeLine),
  ];
  return lines.length === 0
    ? ''
    : fill(sectionText, { lines: lines.join('\n') });
};

/** The request an update boot wakes the agent with, when it has patches. */
export const verifyRequest = (version: string, booted: BootPatches): string =>
  fill(verifyText, {
    version,
    lines: booted.patches.map(outcomeLine).join('\n'),
  });

/** How many patches ended in each status, for a span. */
export const statusCounts = (
  booted: BootPatches
): Readonly<Partial<Record<PatchStatus, number>>> => {
  const counts: Partial<Record<PatchStatus, number>> = {};
  for (const { status } of booted.patches)
    counts[status] = (counts[status] ?? 0) + 1;
  return counts;
};

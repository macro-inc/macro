/**
 * The wake's line about flows: which errands have one, so the agent reaches
 * for `runFlow` without being told. Nothing when there are none.
 */
import type { Section } from '../../events/handlers/prompt.ts';
import { fill } from '../../prompt/fill.ts';
import type { FlowsContext } from './context.ts';
import { currentVersion, type FlowIndex } from './model.ts';
import sectionText from './section.md' with { type: 'text' };
import lineText from './section-line.md' with { type: 'text' };
import parkedText from './section-parked.md' with { type: 'text' };

/** The section's text for these flows, or none. */
export const flowsSection = (
  indexes: readonly FlowIndex[]
): string | undefined => {
  const lines = indexes.flatMap((index) => {
    const version = currentVersion(index);
    return version === undefined
      ? []
      : [
          fill(lineText, {
            name: index.name,
            goal: version.definition.goal,
            state: index.parked === undefined ? '' : fill(parkedText),
          }),
        ];
  });
  return lines.length === 0
    ? undefined
    : fill(sectionText, { flows: lines.join('\n') });
};

export const showFlows: Section<FlowsContext> = async ({ add }, { flows }) => {
  const indexes: FlowIndex[] = [];
  for (const name of await flows.store.names()) {
    const index = await flows.store.index(name).catch(() => undefined);
    if (index !== undefined) indexes.push(index);
  }
  const text = flowsSection(indexes);
  if (text !== undefined) add(text);
};

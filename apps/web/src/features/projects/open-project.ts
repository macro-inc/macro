import { globalSplitManager } from '@app/signal/splitLayout';
import type { useSplitLayout } from '@components/app/split-layout/layout';
import type { OpenSplitResult } from '@components/app/split-layout/layoutManager';
import { Telemetry } from '@macro-inc/observability';
import type { ProjectSection } from './core/project';
import { projectHostedContent } from './project-content';

/** A host action, deliberately outside the reusable feature layers. */
export function openProject(
  layout: ReturnType<typeof useSplitLayout>,
  id: string,
  options: {
    section?: ProjectSection;
    newSplit?: boolean;
    discussionId?: string;
  } = {}
): OpenSplitResult {
  const section = options.discussionId
    ? 'overview'
    : (options.section ?? 'overview');
  const content = projectHostedContent(id, section, options.discussionId);
  const span = Telemetry.span('project.open');
  try {
    span.setAttr('project.id', id);
    span.setAttr('project.section', section);
    span.setAttr('project.has_discussion', options.discussionId !== undefined);
    // A project already on screen moves to the requested section or comment
    // in place; opening it again would only add an empty pane.
    const existing = globalSplitManager()?.getSplitByContent('initiative', id);
    if (existing) {
      existing.replace({
        next: content,
        mergeHistory: true,
        referredFrom: null,
      });
      existing.activate();
      span.setAttr('project.outcome', 'retargeted');
      return { status: 'navigating' };
    }
    const result = layout.openWithSplit(content, {
      preferNewSplit: options.newSplit,
    });
    span.setAttr('project.outcome', result?.status ?? 'unavailable');
    return result;
  } finally {
    span.end();
  }
}

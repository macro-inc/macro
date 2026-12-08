import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableRoutineBackgroundDrafts } from '@core/constant/featureFlags';
import { onCleanup, Show } from 'solid-js';
import { RoutineDescribe } from './components/routine-describe';
import { clampDescription } from './core/routine-draft';
import { newRoutineDraft } from './core/routine-templates';
import {
  discardDraftJob,
  reportDraftJob,
  startDraftJob,
} from './queries/draft-jobs';
import { RoutineAiComposer, useComposerContext } from './routine-ai-composer';
import { startRoutineDraft } from './routine-draft-start';

/**
 * The Routines overview's draft form. A background draft goes on in New
 * routine, which shows its progress; otherwise the draft is made here and
 * opened for review.
 */
export function RoutinesDraftInput(props: {
  defaultModel: string;
  /** A background draft started: show it under way, or ready. */
  onProgress(): void;
  /** A draft made here is ready for review. */
  onReview(): void;
}) {
  const background = useFeatureFlag(enableRoutineBackgroundDrafts);
  return (
    <Show
      when={background().enabled}
      fallback={
        <RoutineAiComposer
          inline
          disabled={background().loading}
          current={() =>
            newRoutineDraft(undefined, {
              defaultModel: props.defaultModel,
              codeSteps: true,
            })
          }
          apply={(draft, description) => {
            startRoutineDraft({
              ...draft,
              description: clampDescription(description),
            });
            props.onReview();
          }}
          defaultModel={props.defaultModel}
          decisionsEnabled
        />
      }
    >
      <BackgroundDraftInput
        defaultModel={props.defaultModel}
        onProgress={props.onProgress}
      />
    </Show>
  );
}

function BackgroundDraftInput(props: {
  defaultModel: string;
  onProgress(): void;
}) {
  const context = useComposerContext({
    defaultModel: () => props.defaultModel,
    decisionsEnabled: () => true,
  });
  // Removed while the request was out: the app's pill and toasts report it.
  let removed = false;
  onCleanup(() => {
    removed = true;
  });
  const describe = async (description: string) => {
    const job = await startDraftJob(description, context());
    if (typeof job === 'string') return job;
    if (job.state === 'failed' && !removed) {
      discardDraftJob(job.id);
      return job.message;
    }
    // A draft still under way is listed already; a finished one isn't.
    if (job.state !== 'drafting') await reportDraftJob(job);
    if (!removed) props.onProgress();
    return undefined;
  };
  return <RoutineDescribe inline onDescribe={describe} />;
}

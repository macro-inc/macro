import { t } from '@app/lib/i18n';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { CollabMarkdownEditor } from '@core/collab-surface/CollabMarkdownEditor';
import { Button } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import { ProjectDescriptionSkeleton } from './components/project-skeletons';
import { createProductionProjectDescriptionSession } from './queries/production-project-description';

function DescriptionSession(props: {
  projectId: string;
  canEdit: boolean;
  onRetry(): void;
  onSettledChange?(settled: boolean): void;
}) {
  const session = createProductionProjectDescriptionSession(props.projectId);
  onCleanup(session.dispose);
  onCleanup(() => props.onSettledChange?.(false));
  createEffect(
    on(session.connectionError, (error) => {
      if (error) props.onSettledChange?.(true);
    })
  );
  return (
    <>
      <CollabMarkdownEditor
        resolveAppLink={useMacroMentionLinkResolver()}
        sourceId={props.projectId}
        session={session}
        canEdit={() => props.canEdit}
        label={t('tasksView.projectDescription')}
        namespace="project-description"
        class="min-h-24 mt-1.5 text-base"
        loadingFallback={<ProjectDescriptionSkeleton />}
        onReady={() => props.onSettledChange?.(true)}
        onError={() => props.onSettledChange?.(true)}
        placeholder={
          props.canEdit
            ? t('tasksView.projectDescriptionPlaceholder')
            : t('tasksView.noDescription')
        }
      />
      <Show when={session.connectionError()}>
        <Button variant="ghost" size="sm" onClick={props.onRetry}>
          {t('tasksView.retryDescription')}
        </Button>
      </Show>
    </>
  );
}

/** Production adapter for the project's collaborative description surface. */
export function ProjectDescription(props: {
  projectId: string;
  canEdit: boolean;
  /**
   * True once the description has laid out its content or failed to, false
   * again when it unmounts or retries.
   */
  onSettledChange?(settled: boolean): void;
}) {
  const [attempt, setAttempt] = createSignal(0);
  // Project refreshes keep the same session; only a new project or retry reopens.
  const identity = createMemo(
    () => ({ projectId: props.projectId, attempt: attempt() }),
    undefined,
    {
      equals: (previous, next) =>
        previous.projectId === next.projectId &&
        previous.attempt === next.attempt,
    }
  );
  return (
    <Suspense fallback={<ProjectDescriptionSkeleton />}>
      <Show when={identity()} keyed>
        {(identity) => (
          <DescriptionSession
            projectId={identity.projectId}
            canEdit={props.canEdit}
            onRetry={() => setAttempt((attempt) => attempt + 1)}
            onSettledChange={props.onSettledChange}
          />
        )}
      </Show>
    </Suspense>
  );
}

import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Dialog, type ManagedDialogProps } from '@ui';
import { createSignal, onCleanup, Show } from 'solid-js';
import type { ProjectDetail } from './core/project';
import {
  failedProjectDraft,
  type ProjectComposerDraft,
  type ProjectComposerSubmission,
} from './primitives/create-project';
import { Projects } from './projects';
import { CreateProject } from './views/create-project';

/**
 * The project composer in a dialog, for a host that uses the project it
 * creates, such as a task's Project picker. Unlike the composer split, it
 * stays open until the server answers: a created project closes it and goes
 * to `onCreated`, and a failure reopens the composer with its draft and the
 * reason.
 */
export function CreateProjectDialog(
  props: ManagedDialogProps & { onCreated: (project: ProjectDetail) => void }
) {
  // Each attempt mounts a fresh composer; a failed one carries its draft.
  const [attempt, setAttempt] = createSignal<{ draft?: ProjectComposerDraft }>(
    {}
  );
  let closed = false;
  onCleanup(() => {
    closed = true;
  });

  const settle = async ({ draft, result }: ProjectComposerSubmission) => {
    let project: ProjectDetail;
    try {
      project = await result;
    } catch (error) {
      if (!closed) setAttempt({ draft: failedProjectDraft(draft, error) });
      return;
    }
    // A dialog dismissed while saving leaves the project unselected.
    if (closed) return;
    props.onOpenChange(false);
    props.onCreated(project);
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      aria-label={t('create.newProject')}
      class="w-[min(40rem,calc(100vw-2rem))] p-0"
    >
      <Projects>
        <Show keyed when={attempt()}>
          {(current) => (
            <CreateProject
              initialDraft={current.draft}
              onClose={() => props.onOpenChange(false)}
              onSubmit={(submission) =>
                fireAndForget(settle(submission), 'projects')
              }
            />
          )}
        </Show>
      </Projects>
    </Dialog>
  );
}

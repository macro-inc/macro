import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Dialog, type ManagedDialogProps } from '@ui';
import { onCleanup } from 'solid-js';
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
 * to `onCreated`, and a failure closes it and hands its draft, with the
 * reason, to `onFailed` to open again.
 */
export function CreateProjectDialog(
  props: ManagedDialogProps & {
    initialDraft?: ProjectComposerDraft;
    onCreated: (project: ProjectDetail) => void;
    onFailed: (draft: ProjectComposerDraft) => void;
  }
) {
  let closed = false;
  onCleanup(() => {
    closed = true;
  });

  const settle = async ({ draft, result }: ProjectComposerSubmission) => {
    let project: ProjectDetail;
    try {
      project = await result;
    } catch (error) {
      // A dialog dismissed while saving was abandoned with its draft.
      if (closed) return;
      props.onOpenChange(false);
      props.onFailed(failedProjectDraft(draft, error));
      return;
    }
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
        <CreateProject
          initialDraft={props.initialDraft}
          onClose={() => props.onOpenChange(false)}
          onSubmit={(submission) =>
            fireAndForget(settle(submission), 'projects')
          }
        />
      </Projects>
    </Dialog>
  );
}

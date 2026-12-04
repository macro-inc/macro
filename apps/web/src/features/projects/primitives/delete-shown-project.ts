import { type Accessor, createSignal, onCleanup } from 'solid-js';
import { canDeleteProject, type ProjectDetail } from '../core/project';

type ShownProjectDeleteOptions = {
  project: Accessor<ProjectDetail>;
  remove(projectId: string): Promise<void>;
  onDeleted(projectId: string): void;
};

/**
 * Deletes the project a page shows. The refresh that follows a delete drops
 * the project, which disposes the page's header (and this owner) before
 * `remove` resolves, so nothing reads the project once the delete is sent.
 */
export function createShownProjectDelete(options: ShownProjectDeleteOptions) {
  const [error, setError] = createSignal<string>();
  let alive = true;
  onCleanup(() => {
    alive = false;
  });
  const run = async () => {
    const project = options.project();
    if (!canDeleteProject(project)) {
      setError('Only the project owner can delete it.');
      return;
    }
    const projectId = project.id;
    const onDeleted = options.onDeleted;
    setError(undefined);
    try {
      await options.remove(projectId);
    } catch (failure) {
      if (!alive || options.project().id !== projectId) return;
      setError(
        failure instanceof Error ? failure.message : 'Could not delete project.'
      );
      return;
    }
    onDeleted(projectId);
  };
  return { error, run };
}

import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { ProjectSource } from '../context/projects-context';
import { canDeleteProject, type ProjectDetail } from '../core/project';

type ShownProjectDeleteOptions = {
  project: Accessor<ProjectDetail>;
  remove(projectId: string): Promise<void>;
  onDeleted(projectId: string): void;
};

/**
 * Deletes the project a page shows. The refresh that follows a delete drops
 * the project, which can dispose the page's header (and this owner) before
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

type ShownProjectHoldOptions = {
  /** The project the page shows. */
  id: Accessor<string>;
  source: ProjectSource;
  remove(projectId: string): Promise<void>;
};

type HeldProject = {
  project: ProjectDetail;
  properties: ReturnType<ProjectSource['properties']>;
};

/**
 * Keeps the page's project on screen while the page's own delete of it is out,
 * as a document's page does: the delete resolves only after the refresh that
 * drops the project, which would otherwise empty the page to its skeleton or
 * "Project unavailable" before the delete returns and the page leaves. A
 * refused delete lets the project go back to what the source reads; a finished
 * one holds it until the page releases it after leaving.
 */
export function createShownProjectDeleteHold(options: ShownProjectHoldOptions) {
  const [held, setHeld] = createSignal<HeldProject>();
  const holding = () => {
    const kept = held();
    return kept?.project.id === options.id() ? kept : undefined;
  };
  const source: ProjectSource = {
    project: () => options.source.project() ?? holding()?.project,
    properties: () => {
      const kept = holding();
      return kept && !options.source.project()
        ? kept.properties
        : options.source.properties();
    },
    loading: () => !holding() && options.source.loading(),
    error: () => (holding() ? undefined : options.source.error()),
    refresh: () => options.source.refresh(),
  };
  const release = (projectId: string) =>
    setHeld((current) =>
      current?.project.id === projectId ? undefined : current
    );
  const remove = async (projectId: string) => {
    const project = options.source.project();
    const kept =
      project?.id === projectId
        ? { project, properties: [...options.source.properties()] }
        : undefined;
    if (kept) setHeld(kept);
    try {
      await options.remove(projectId);
    } catch (failure) {
      if (kept) setHeld((current) => (current === kept ? undefined : current));
      throw failure;
    }
  };
  return { source, remove, release };
}

import type { ProjectCreationInput } from '../../context/projects-context';
import { createProject } from './store';

/** `queries/create-project`'s mutation over the in-memory server. */
export function createProjectMutation() {
  return {
    mutateAsync: (input: ProjectCreationInput) => createProject(input),
  };
}

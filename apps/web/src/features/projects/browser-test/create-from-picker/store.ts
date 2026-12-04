import { createSignal } from 'solid-js';
import type { ProjectCreationInput } from '../../context/projects-context';
import type { ProjectDetail } from '../../core/project';

/** The projects the picker lists, newest first, held in memory. */
export const [projects, setProjects] = createSignal<
  { id: string; name: string }[]
>([
  { id: 'project-launch', name: 'Launch plan' },
  { id: 'project-hiring', name: 'Hiring' },
]);

/** A project a later page lists, after the ones already shown. */
export function listLater(name: string) {
  setProjects((listed) => [...listed, { id: `project-later-${name}`, name }]);
}

/** Every create the server received, by name. */
export const [creates, setCreates] = createSignal<string[]>([]);

const CREATE_MS = 600;

/**
 * The server's create: a short wait, then the project is listed. A name
 * starting with "Fail" is refused, as a server would refuse it.
 */
export async function createProject(
  input: ProjectCreationInput
): Promise<ProjectDetail> {
  setCreates((names) => [...names, input.name]);
  await new Promise((resolve) => setTimeout(resolve, CREATE_MS));
  if (input.name.startsWith('Fail')) {
    throw new Error('A project with this name could not be created.');
  }
  const id = `project-${projects().length + 1}`;
  setProjects((listed) => [{ id, name: input.name }, ...listed]);
  const now = new Date().toISOString();
  return {
    id,
    name: input.name,
    ownerId: 'macro|viewer@example.com',
    memberIds: [],
    taskIds: [],
    access: 'owner',
    createdAt: now,
    updatedAt: now,
  };
}

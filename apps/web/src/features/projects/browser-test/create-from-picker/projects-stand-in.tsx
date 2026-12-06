import type { ParentProps } from 'solid-js';
import {
  type ProjectsContext,
  ProjectsProvider,
} from '../../context/projects-context';
import { createProject } from './store';

const unavailable = (): never => {
  throw new Error('Capability unavailable in the create-from-picker fixture');
};

const CONTEXT: ProjectsContext = {
  userId: () => 'macro|viewer@example.com',
  createCollectionSource: unavailable,
  createProjectSource: unavailable,
  createProjectIdentitySource: unavailable,
  createPropertyDefinitionsSource: () => ({
    properties: () => [],
    loading: () => false,
    error: () => undefined,
  }),
  createCommands: () => ({
    createTask: unavailable,
    pending: () => false,
    create: createProject,
    rename: unavailable,
    setMembers: unavailable,
    delete: unavailable,
    deleteMany: unavailable,
    saveProperty: unavailable,
    saveProperties: unavailable,
    assignTasks: unavailable,
  }),
};

/** `projects.tsx`'s provider over the in-memory server. */
export function Projects(props: ParentProps) {
  return (
    <ProjectsProvider context={CONTEXT}>{props.children}</ProjectsProvider>
  );
}

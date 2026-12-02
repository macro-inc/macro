import type { DateProperty, Property } from '@property/types';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { ProjectsContext } from '../context/projects-context';
import type { ProjectDetail } from '../core/project';
import { createProjectComposer, failedProjectDraft } from './create-project';
import { withProjectPropertyValue } from './property-draft';

const project: ProjectDetail = {
  id: 'project-id',
  name: 'Release',
  updatedAt: '',
  createdAt: '',
  ownerId: 'owner',
  memberIds: [],
  taskIds: [],
  access: 'owner',
};
function commands() {
  return {
    createTask: vi.fn(async () => null),
    pending: () => false,
    create: vi.fn(async () => project),
    rename: vi.fn(async () => {}),
    setMembers: vi.fn(async () => {}),
    assignTasks: vi.fn(async () => []),
    delete: vi.fn(async () => {}),
    deleteMany: vi.fn(async (): Promise<string[]> => []),
    saveProperties: vi.fn(async () => {}),
    saveProperty: vi.fn(async () => {}),
  } satisfies ReturnType<ProjectsContext['createCommands']>;
}

const dueDate = {
  propertyId: 'due',
  propertyDefinitionId: 'due',
  displayName: 'Due date',
  valueType: 'DATE',
  value: null,
  isMultiSelect: false,
  isMetadata: false,
  isSystemProperty: true,
  owner: { scope: 'system' },
  createdAt: '',
  updatedAt: '',
} satisfies Property;
const dueValue = {
  valueType: 'DATE' as const,
  value: new Date('2026-10-01T00:00:00Z'),
};

describe('project creation', () => {
  it('submits once with its values, defaulting team sharing and leaving unset properties to the server', () =>
    createRoot(async (dispose) => {
      const service = commands();
      const composer = createProjectComposer(service);
      composer.setName('  Release  ');
      composer.setDescription('Goals');
      composer.saveDraft(dueDate, dueValue);
      const submission = composer.submit();
      expect(composer.pending()).toBe(true);
      expect(composer.submit()).toBeUndefined();
      expect(service.create).toHaveBeenCalledOnce();
      expect(service.create).toHaveBeenCalledWith({
        name: 'Release',
        description: 'Goals',
        shareWithTeam: true,
        properties: [{ property: dueDate, value: dueValue }],
      });
      expect(service.saveProperty).not.toHaveBeenCalled();
      expect(await submission?.result).toBe(project);
      dispose();
    }));

  it('does not submit an unnamed project', () =>
    createRoot((dispose) => {
      const service = commands();
      const composer = createProjectComposer(service);
      composer.setName('   ');
      expect(composer.submit()).toBeUndefined();
      expect(composer.pending()).toBe(false);
      expect(service.create).not.toHaveBeenCalled();
      dispose();
    }));

  it("reopens a failure with its draft and the server's reason", () => {
    const draft = {
      name: 'Release',
      description: '',
      shareWithTeam: true,
      properties: [{ property: dueDate, value: dueValue }],
    };
    expect(failedProjectDraft(draft, new Error('Name is too long'))).toEqual({
      ...draft,
      error: 'Name is too long',
    });
    expect(failedProjectDraft(draft, 'offline')).toEqual({
      ...draft,
      error: 'Could not create project.',
    });
  });
});

const due: DateProperty = {
  propertyId: 'due',
  propertyDefinitionId: 'due',
  displayName: 'Due Date',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'DATE',
  value: null,
};

it('keeps whether a drafted date has its time of day, and drops it for a whole day', () => {
  const at = new Date(2026, 10, 26, 14);
  const timed = withProjectPropertyValue(due, {
    valueType: 'DATE',
    value: at,
    hasTime: true,
  });
  expect(timed).toMatchObject({ value: at, hasTime: true });

  const day = withProjectPropertyValue(timed, {
    valueType: 'DATE',
    value: new Date(2026, 10, 27),
  });
  expect(day).toMatchObject({ value: new Date(2026, 10, 27) });
  expect('hasTime' in day).toBe(false);
});

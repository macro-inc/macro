/** The parent of the fixture's `orphan` task: a task that is not in the list. */
export const ABSENT_PARENT = '01a0cf92-3101-7e21-9a20-6e21058d20e0';

/**
 * Three custom task properties, as the service lists them. A column layout
 * can show each as a column after the five built-in ones.
 */
export const CUSTOM_PROPERTIES = [
  { id: '01a0cf92-3101-7e21-9a20-6e21058d20e1', name: 'Stage' },
  { id: '01a0cf92-3101-7e21-9a20-6e21058d20e2', name: 'Team' },
  { id: '01a0cf92-3101-7e21-9a20-6e21058d20e3', name: 'Estimate' },
];

/** The option of Stage, the first custom property, that `parent` is at. */
export const STAGE_DESIGN = {
  id: '01a0cf92-3101-7e21-9a20-6e21058d20e4',
  label: 'Design',
};

/**
 * The people of `?people`: each task's creator and its assignees, by task.
 * `parent` has two assignees, so its cell shows a count.
 */
export const TASK_PEOPLE: Record<
  string,
  { creator: string; assignees: string[] }
> = {
  grandchild: { creator: 'macro|viewer@example.com', assignees: [] },
  'child-two': {
    creator: 'macro|robin.longname@example.com',
    assignees: ['macro|robin.longname@example.com'],
  },
  parent: {
    creator: 'macro|pat@example.com',
    assignees: ['macro|pat@example.com', 'macro|robin.longname@example.com'],
  },
  orphan: {
    creator: 'macro|robin.longname@example.com',
    assignees: ['macro|viewer@example.com'],
  },
  'child-one': { creator: 'macro|viewer@example.com', assignees: [] },
};

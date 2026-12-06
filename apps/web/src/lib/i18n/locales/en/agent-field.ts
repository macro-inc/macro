/** The Agent field on tasks and projects: its pills, menu and confirmation. */
export default {
  agent: 'Agent',
  people: 'People',
  peopleAndAgents: 'People and agents',
  searchPeopleAndAgents: 'Search people and agents...',
  agents: 'Agents',
  assignToAgent: 'Assign to agent',
  worksAutomatically: 'works automatically',
  projectAgent: 'project agent',
  worksAutomaticallyDetail: 'Works automatically',
  replaces: 'Replaces {{name}}',
  createAgent: 'Create an agent',
  confirmTitle: 'Add {{agent}} to {{project}}?',
  confirmBody:
    '{{agent}} will work on every task created in or moved into {{project}} from now on, using your AI allowance.',
  confirmExisting: {
    one: 'The {{count}} task already here won’t be assigned.',
    other: 'The {{count}} tasks already here won’t be assigned.',
  },
  confirmAdd: 'Add agent',
  thisProject: 'this project',
  templateSkippedAgents: {
    one: 'The project was created without one of the template’s agents: you can’t use it.',
    other:
      'The project was created without {{count}} of the template’s agents: you can’t use them.',
  },
  projectNote:
    'A project’s agent works on every task created in or moved into the project, using your AI allowance. Tasks already in it aren’t assigned.',
};

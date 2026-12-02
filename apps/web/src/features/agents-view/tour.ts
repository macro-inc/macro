import { VIEW_SHELL_TOUR } from '@app/components/view-shell/tour';
import { APP_TOUR } from '@app/features/command/sidebar/tour';
import {
  defineViewTour,
  type ViewTourStep,
} from '@app/features/tours/core/view-tour';
import { defineTourTargets } from '@ui/components/Tour';

export const AGENTS_TOUR = defineTourTargets('agents', [
  'modeSwitch',
  'repositoryToggle',
  'rosterNav',
  'picker',
  'composer',
  'agentList',
  'agentSetup',
]);

const openComposer = {
  entry: APP_TOUR.createMenu,
  entryLabel: 'Choose Create → Agent to start a conversation',
};

const openRoster = {
  entry: [AGENTS_TOUR.rosterNav, VIEW_SHELL_TOUR.sidebarToggle],
  entryLabel: 'Open Agents to continue',
};

/** The steps after the composer's, the same in both tours. */
const rosterSteps: ViewTourStep[] = [
  {
    target: AGENTS_TOUR.agentList,
    ...openRoster,
    title: 'Chat agents work with your context',
    description:
      'Chat agents use instructions and connected tools to research, write, and work with your documents and conversations. Your team and private agents live here.',
  },
  {
    target: AGENTS_TOUR.agentSetup,
    ...openRoster,
    title: 'Coding agents work on code',
    description:
      'Coding agents run in Cursor or on a machine you pair with macrod. Connect them here, then choose where each agent runs when you create it.',
  },
  {
    target: AGENTS_TOUR.agentList,
    ...openRoster,
    title: 'Share agents with your team',
    description:
      'Team agents are available to teammates; private agents belong to you. When creating or editing an agent, choose Team or Private alongside its instructions and tools.',
  },
  {
    target: APP_TOUR.createMenu,
    title: 'Put recurring work on a schedule',
    description:
      'Use Create → Routine to give an agent instructions and a schedule—for example, a weekly summary or daily triage. Review the routine’s runs and pause it when you need to.',
  },
];

/** The tour of the composer with its Chat / Code switch. */
export const agentsTour = defineViewTour({
  id: 'agents',
  title: 'Agents',
  steps: [
    {
      target: AGENTS_TOUR.modeSwitch,
      ...openComposer,
      title: 'Choose Chat or Code',
      description:
        'Chat starts an agent that works with your documents and apps. Code starts a coding agent on a repository. Filter the sidebar to find either kind.',
    },
    {
      target: AGENTS_TOUR.picker,
      ...openComposer,
      title: 'Choose your agent and model',
      description:
        'Open this picker to choose an agent for the current mode. In Chat, Macro’s models are listed here too; each agent’s submenu lets you choose a model for that conversation.',
    },
    ...rosterSteps,
  ],
});

/**
 * The same tour for the composer without the switch
 * (`enableComposerAutoMode`). It shares the id, so finishing either one
 * finishes both.
 */
export const unifiedAgentsTour = defineViewTour({
  id: 'agents',
  title: 'Agents',
  steps: [
    {
      target: AGENTS_TOUR.picker,
      ...openComposer,
      title: 'Choose your agent and model',
      description:
        'Open this picker to choose an agent or one of Macro’s models; each agent’s submenu lets you choose a model for that conversation. On Auto, Macro picks the model for each prompt and starts your coding agent when a prompt needs one.',
    },
    {
      target: AGENTS_TOUR.repositoryToggle,
      ...openComposer,
      title: 'Work in a repository',
      description:
        'Turn this on to start a coding agent on a repository and branch. Picking a coding agent turns it on for you. Filter the sidebar to find chat or coding conversations.',
    },
    ...rosterSteps,
  ],
});

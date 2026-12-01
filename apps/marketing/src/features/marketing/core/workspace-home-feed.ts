import type { WorkspaceView } from './dummy-workspace';
import type { HomepagePersonId } from './homepage-demo-people';

export type HomeFeedItem = {
  view: WorkspaceView;
  id: string;
  title?: string;
  person?: HomepagePersonId;
  thread?: string;
  coding?: boolean;
};

/** Interleaved recent work, rather than separate inventories of each type. */
export const sampleHomeFeed: { title: string; items: HomeFeedItem[] }[] = [
  {
    title: 'Last hour',
    items: [
      {
        view: 'messages',
        id: 'dm-julia',
        person: 'eric',
        title: 'Eric Hayes',
      },
      {
        view: 'agents',
        id: 'deploy',
        coding: true,
        title: 'Grok Build · Fix the deploy pipeline',
      },
      { view: 'messages', id: 'launch', title: 'launch' },
      {
        view: 'messages',
        id: 'engineers',
        thread: 'eng-release',
        title: 'Rahul Batra replied in #engineers',
      },
      { view: 'email', id: 'dana' },
      {
        view: 'agents',
        id: 'customer-summary',
        title: 'Summarize customer conversations',
      },
      { view: 'documents', id: 'plan' },
    ],
  },
  {
    title: 'This afternoon',
    items: [
      { view: 'messages', id: 'agents-team', title: 'agents-team' },
      { view: 'tasks', id: 'announcement' },
      {
        view: 'messages',
        id: 'launch',
        thread: 'm1',
        title: 'Eric Hayes and Rahul Batra in #launch',
      },
      {
        view: 'agents',
        id: 'invite-review',
        coding: true,
        title: 'Claude Code · Review the invite flow',
      },
      { view: 'spreadsheet', id: 'launch-metrics' },
      { view: 'messages', id: 'product', title: 'product' },
      {
        view: 'agents',
        id: 'launch-status',
        title: 'What’s left before launch?',
      },
      { view: 'messages', id: 'dm-teo', person: 'rahul', title: 'Rahul Batra' },
      { view: 'documents', id: 'rollout' },
      {
        view: 'messages',
        id: 'design',
        thread: 'design-review',
        title: 'Austin Barron replied in #design',
      },
      { view: 'tasks', id: 'invite' },
      {
        view: 'agents',
        id: 'release-notes',
        coding: true,
        title: 'Grok Build · Prepare the release notes',
      },
      { view: 'messages', id: 'customers', title: 'customers' },
    ],
  },
];

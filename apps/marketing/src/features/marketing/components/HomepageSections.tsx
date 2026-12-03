import CrmIcon from '@icon/system/regular/buildings.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import BookingIcon from '@icon/system/regular/calendar-check.svg';
import ChatIcon from '@icon/system/regular/chats-circle.svg';
import EmailIcon from '@icon/system/regular/envelope.svg';
import DocsIcon from '@icon/system/regular/file.svg';
import DriveIcon from '@icon/system/regular/folder-simple.svg';
import GitHubIcon from '@icon/system/regular/git-pull-request.svg';
import HomeIcon from '@icon/system/regular/house.svg';
import TasksIcon from '@icon/system/regular/list-checks.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import CallsIcon from '@icon/system/regular/phone-call.svg';
import AgentsIcon from '@icon/system/regular/sparkle.svg';
import SheetsIcon from '@icon/system/regular/table.svg';
import { For } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import agentsScreen from '../../../assets/homepage/agents.webp';
import agentsScreenLight from '../../../assets/homepage/agents-light.webp';
import calendarScreen from '../../../assets/homepage/calendar.webp';
import calendarScreenLight from '../../../assets/homepage/calendar-light.webp';
import callsScreen from '../../../assets/homepage/calls.webp';
import callsScreenLight from '../../../assets/homepage/calls-light.webp';
import chatScreen from '../../../assets/homepage/chat-thread.webp';
import chatScreenLight from '../../../assets/homepage/chat-thread-light.webp';
import crmScreen from '../../../assets/homepage/crm.webp';
import crmScreenLight from '../../../assets/homepage/crm-light.webp';
import docsScreen from '../../../assets/homepage/docs-split.webp';
import docsScreenLight from '../../../assets/homepage/docs-split-light.webp';
import inboxScreen from '../../../assets/homepage/inbox.webp';
import inboxScreenLight from '../../../assets/homepage/inbox-light.webp';
import mailScreen from '../../../assets/homepage/mail-thread.webp';
import mailScreenLight from '../../../assets/homepage/mail-thread-light.webp';
import pullRequestScreen from '../../../assets/homepage/pull-request.webp';
import pullRequestScreenLight from '../../../assets/homepage/pull-request-light.webp';
import tasksScreen from '../../../assets/homepage/tasks-board.webp';
import tasksScreenLight from '../../../assets/homepage/tasks-board-light.webp';
import type { TutorialVideoId } from '../core/tutorial-videos';
import { FeaturePageSection } from './FeaturePage';
import { HomepageBlog } from './HomepageBlog';
import { HomepageClosing } from './HomepageClosing';
import {
  HomepageFeatureDetails,
  type ProductPagePath,
} from './HomepageFeatureDetails';
import { HomepageTestimonials } from './HomepageTestimonials';
import { HomepageScreen } from './homepage/HomepageScreen';
import './homepage/homepage-sections.css';

type Section = {
  id: string;
  product: string;
  icon: typeof HomeIcon;
  title: string;
  description: string;
  tutorial: TutorialVideoId;
  screen: string;
  alt: string;
  /** The light palette's capture, from the website's sample workspace. */
  light: { screen: string; alt: string };
  fit?: 'bleed' | 'full';
  page?: { title: string; path: ProductPagePath | '/docs/product/home' };
};

const SECTIONS: readonly Section[] = [
  {
    id: 'home',
    product: 'Macro Home',
    icon: HomeIcon,
    title: 'Replace 27 tabs with one inbox.',
    description:
      'Home brings messages, tasks, and pull requests into one prioritized inbox. Use keyboard shortcuts to jump from an email in Macro Mail to a review in Macro GitHub.',
    tutorial: 'home',
    screen: inboxScreen,
    alt: 'Macro Home with a pull request open beside the list: its description, status and a review request',
    light: {
      screen: inboxScreenLight,
      alt: 'Macro Home with an email open beside the list of chats, channels, emails and tasks',
    },
    page: { title: 'Home', path: '/docs/product/home' },
  },
  {
    id: 'email',
    product: 'Macro Mail',
    icon: EmailIcon,
    title: 'Organized and prioritized email.',
    description:
      'Read and reply across all your Google and Microsoft accounts in one inbox. AI flags what needs your attention, and keyboard shortcuts let you fly through the rest.',
    tutorial: 'mail',
    screen: mailScreen,
    alt: 'An email open in Macro Mail, with a task just created from it',
    light: {
      screen: mailScreenLight,
      alt: 'An email thread open in Macro Mail, with its participants and a reply box',
    },
    page: { title: 'Email', path: '/email' },
  },
  {
    id: 'chat',
    product: 'Macro Chat',
    icon: ChatIcon,
    title: 'Chat for people and agents.',
    description:
      'Your teammates and Macro Agents share the same channels and DMs. Mention an agent in a thread and it can work from the conversation you’ve already had.',
    tutorial: 'chat',
    screen: chatScreen,
    alt: 'The launch-team channel with a thread showing its first replies inline, and a task created from a message',
    light: {
      screen: chatScreenLight,
      alt: 'The launch channel in Macro Chat with a thread’s replies inline and a reply being written',
    },
    page: { title: 'Chat', path: '/channels' },
  },
  {
    id: 'tasks',
    product: 'Macro Tasks',
    icon: TasksIcon,
    title: 'Turn conversations into tasks.',
    description:
      'Macro automatically creates tasks from conversations in Macro Chat and links back to the thread. Assign one to a teammate or an agent and track it through the pull request.',
    tutorial: 'tasks',
    screen: tasksScreen,
    alt: 'Tasks as a board grouped by priority',
    light: {
      screen: tasksScreenLight,
      alt: 'Macro Tasks as a board grouped by priority, each card showing its project and assignee',
    },
    page: { title: 'Tasks', path: '/tasks' },
  },
  {
    id: 'docs',
    product: 'Macro Docs',
    icon: DocsIcon,
    title: 'High speed agentic documents.',
    description:
      'Write in plain markdown and edit live with teammates and agents. You can @mention anything in your workspace so readers can open the original context right from the doc.',
    tutorial: 'docs',
    screen: docsScreen,
    alt: 'A requirements doc on the left mentioning a task, with the task open in a split on the right',
    light: {
      screen: docsScreenLight,
      alt: 'A rollout plan in Macro Docs with tags, next steps and a discussion below',
    },
    fit: 'full',
    page: { title: 'Docs', path: '/documents' },
  },
  {
    id: 'calendar',
    product: 'Macro Calendar',
    icon: CalendarIcon,
    title: 'A really fast calendar with agents that do the scheduling.',
    description:
      'Let Macro Agents schedule across Google and Microsoft calendars. Guest answers from Macro Booking Links flow into Macro CRM.',
    tutorial: 'calendar',
    screen: calendarScreen,
    alt: 'A week view in Macro Calendar with upcoming events in the sidebar',
    light: {
      screen: calendarScreenLight,
      alt: 'Macro Calendar: a week view with upcoming events in the sidebar',
    },
    page: { title: 'Calendar', path: '/calendar' },
  },
  {
    id: 'calls',
    product: 'Macro Calls',
    icon: CallsIcon,
    title: 'Calls feed into team memory.',
    description:
      'Start a call from Macro Chat. Macro Agents turn the transcript into Macro Tasks, notes in Macro Docs, and updates in Macro CRM.',
    tutorial: 'calls',
    screen: callsScreen,
    alt: 'A list of recorded calls, each with a one-line summary',
    light: {
      screen: callsScreenLight,
      alt: 'A channel’s Calls tab in Macro listing recorded calls with their summaries and attendees',
    },
    page: { title: 'Calls', path: '/calls' },
  },
  {
    id: 'crm',
    product: 'Macro CRM',
    icon: CrmIcon,
    title: 'CRM that keeps itself up to date.',
    description:
      'See Macro Mail threads, Macro Calls transcripts, and Macro Booking Links responses on each company record. Macro Agents update deal stages.',
    tutorial: 'crm',
    screen: crmScreen,
    alt: 'Companies grouped into Lead, Demo, Customer and Churned, with owner and revenue',
    light: {
      screen: crmScreenLight,
      alt: 'A company record in Macro CRM with its description and a team discussion',
    },
    page: { title: 'CRM', path: '/crm' },
  },
  {
    id: 'agents',
    product: 'Macro Agents',
    icon: AgentsIcon,
    title: 'Agents with omniscient context.',
    description:
      'Your agents share your team’s memory across conversations and docs. Bring your own coding agent or tag one in Macro Chat to pick up a task with the context it needs.',
    tutorial: 'agents',
    screen: agentsScreen,
    alt: 'A channel where a teammate mentions Cursor and the agent replies with the change it made',
    light: {
      screen: agentsScreenLight,
      alt: 'A channel where a teammate mentions the Cursor agent and it replies in the thread',
    },
    page: { title: 'Agents', path: '/agents' },
  },
  {
    id: 'coding',
    product: 'Macro GitHub',
    icon: GitHubIcon,
    title: 'From bug report to merged PR.',
    description:
      'Open a Macro GitHub pull request beside the conversation that started it. Read the diff, discuss the fix in Macro Chat, and merge it right from the channel.',
    tutorial: 'github',
    screen: pullRequestScreen,
    alt: 'An engineering channel with a pull request open in a split: description, review comments and a Merge button',
    light: {
      screen: pullRequestScreenLight,
      alt: 'A pull request in Macro with its description and discussion beside the changed files',
    },
    page: { title: 'pull requests', path: '/github' },
  },
];

const MODULES = [
  { label: 'Email', href: '/email', icon: EmailIcon },
  { label: 'Chat', href: '/channels', icon: ChatIcon },
  { label: 'Docs', href: '/documents', icon: DocsIcon },
  { label: 'Tasks', href: '/tasks', icon: TasksIcon },
  { label: 'Calendar', href: '/calendar', icon: CalendarIcon },
  { label: 'Calls', href: '/calls', icon: CallsIcon },
  { label: 'CRM', href: '/crm', icon: CrmIcon },
  { label: 'Agents', href: '/agents', icon: AgentsIcon },
  { label: 'Booking links', href: '/booking-links', icon: BookingIcon },
  { label: 'Search', href: '/docs/product/search', icon: SearchIcon },
  { label: 'Drive', href: '/drive', icon: DriveIcon },
  { label: 'Sheets', href: '/spreadsheets', icon: SheetsIcon },
];

/** Everything below the homepage introduction: one section per product. */
export function HomepageSections() {
  return (
    <>
      <For each={SECTIONS}>
        {(section) => (
          <FeaturePageSection
            id={section.id}
            aura={section.tutorial}
            title={section.title}
            description={section.description}
          >
            <HomepageScreen
              product={section.product}
              icon={section.icon}
              tutorial={section.tutorial}
              src={section.screen}
              alt={section.alt}
              light={{ src: section.light.screen, alt: section.light.alt }}
              fit={section.fit}
              page={section.page}
            />
          </FeaturePageSection>
        )}
      </For>
      <FeaturePageSection
        id="pricing"
        aura="home"
        title="One plan for all your work."
        description="Start free. Get every module for $40 a seat, including $20 of AI."
        more={<HomepageFeatureDetails title="pricing" path="/pricing" />}
      >
        <ul class="homepage-modules" aria-label="Included modules">
          <For each={MODULES}>
            {(module) => (
              <li>
                <a href={module.href}>
                  <Dynamic component={module.icon} aria-hidden="true" />
                  {module.label}
                </a>
              </li>
            )}
          </For>
        </ul>
      </FeaturePageSection>
      <HomepageTestimonials />
      <HomepageBlog />
      <HomepageClosing />
    </>
  );
}

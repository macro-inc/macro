import { IS_MAC } from '@core/constant/isMac';
import { cn, Hotkey } from '@ui';
import { For, Index, type JSX, Show } from 'solid-js';
import { SettingsPage, SettingsSection } from './primitives';

interface ShortcutItem {
  description: JSX.Element;
  keys: string[];
}

interface ShortcutSection {
  title: string;
  items: ShortcutItem[];
}

const cmdOrCtrl = IS_MAC ? 'cmd' : 'ctrl';

const shortcutSections: ShortcutSection[] = [
  {
    title: 'Core',
    items: [
      {
        keys: [`${cmdOrCtrl}+k`],
        description: 'Open the command menu',
      },
      {
        keys: [`${cmdOrCtrl}+f`],
        description: 'Search in current view',
      },
      { keys: ['c'], description: 'Open the create menu' },
      {
        keys: [`${cmdOrCtrl}+;`],
        description: 'Open settings panel',
      },
      { keys: ['/'], description: 'Go to search view' },
      {
        keys: [`${cmdOrCtrl}+j`],
        description: 'Focus AI chat',
      },
      {
        keys: ['g'],
        description:
          'Go to a view: then h Home, i Notifications (Home without them), a Agents, e Email (Signal), s Sent, f Files, d Documents, t Tasks, r Calendar, c Channels, o Customers; ? lists every letter, including those behind flags',
      },
      {
        keys: ['?'],
        description: 'Show shortcuts for the current view',
      },
    ],
  },
  {
    title: 'Splits',
    items: [
      {
        keys: ['opt+['],
        description: 'Go back in current split',
      },
      {
        keys: ['opt+]'],
        description: 'Go forward in current split',
      },
      {
        keys: ['shift+arrowleft'],
        description: 'Focus split to the left',
      },
      {
        keys: ['shift+arrowright'],
        description: 'Focus split to the right',
      },
      {
        keys: ['shift+arrowup'],
        description: 'Focus split above',
      },
      {
        keys: ['shift+arrowdown'],
        description: 'Focus split below',
      },
      {
        keys: ['cmd+escape'],
        description: 'Back to list / close split',
      },
      {
        keys: ['shift+escape'],
        description: 'Spotlight split',
      },
      { keys: ['\\'], description: 'Create a split' },
      {
        keys: ['|'],
        description: 'Create a split below',
      },
    ],
  },
  {
    title: 'Tabs',
    items: [
      {
        keys: ['tab'],
        description:
          'Next tab at the top of the pane you are in. In a field, an editor or on a button, Tab moves focus as usual',
      },
      {
        keys: ['shift+tab'],
        description: 'Previous tab at the top of the pane',
      },
      {
        keys: ['1'],
        description:
          'Go to a tab at the top of the pane by its position, 1 to 9',
      },
      ...(IS_MAC
        ? [
            {
              keys: ['ctrl+tab'],
              description: 'Next window tab (Mac app)',
            },
            {
              keys: ['opt+cmd+arrowright'],
              description: 'Next window tab (Mac app)',
            },
            {
              keys: ['opt+cmd+arrowleft'],
              description: 'Previous window tab (Mac app)',
            },
            {
              keys: ['cmd+1'],
              description: 'Go to a window tab by its position (Mac app)',
            },
          ]
        : []),
    ],
  },
  {
    title: 'Unified List',
    items: [
      {
        keys: ['enter'],
        description: 'Open item in current split',
      },
      {
        keys: ['shift+enter'],
        description: 'Open item in a new split',
      },
      {
        keys: ['opt+enter'],
        description: 'Open item in place of the preview',
      },
      { keys: ['arrowup'], description: 'Move up' },
      { keys: ['arrowdown'], description: 'Move down' },
      {
        keys: ['shift+arrowup'],
        description: 'Select up',
      },
      {
        keys: ['shift+arrowdown'],
        description: 'Select down',
      },
      {
        keys: ['arrowleft'],
        description: 'Collapse item',
      },
      {
        keys: ['arrowright'],
        description: 'Expand item',
      },
      { keys: ['space'], description: 'Preview item' },
      { keys: ['f'], description: 'Open filter menu' },
      { keys: ['x'], description: 'Select items' },
      { keys: ['e'], description: 'Mark done' },
      { keys: ['u'], description: 'Mark unread' },
      {
        keys: ['shift+u'],
        description: 'Mark read',
      },
      {
        keys: ['#'],
        description: 'Delete email',
      },
    ],
  },
  {
    title: 'Email',
    items: [
      { keys: ['s'], description: 'Star or unstar' },
      {
        keys: ['shift+m'],
        description: 'Mute or unmute',
      },
      { keys: ['z'], description: 'Undo the last action' },
      {
        keys: ['escape'],
        description: 'Back to the list, then to Signal',
      },
      {
        keys: ['n', 'arrowdown'],
        description: 'Next message',
      },
      {
        keys: ['p', 'arrowup'],
        description: 'Previous message',
      },
      {
        keys: ['o'],
        description: 'Expand or collapse message',
      },
      {
        keys: ['shift+o'],
        description: 'Expand all messages',
      },
      {
        keys: ['space'],
        description: 'Scroll down a page',
      },
      {
        keys: ['shift+space'],
        description: 'Scroll up a page',
      },
      {
        keys: [`${cmdOrCtrl}+arrowup`],
        description: 'Jump to top of list',
      },
      {
        keys: [`${cmdOrCtrl}+arrowdown`],
        description: 'Jump to bottom of list',
      },
      {
        keys: ['shift+v'],
        description: 'Show or hide the reading pane',
      },
    ],
  },
  {
    title: 'Email drafts',
    items: [
      {
        keys: [`shift+${cmdOrCtrl}+.`, `shift+${cmdOrCtrl}+d`],
        description: 'Discard draft',
      },
      {
        keys: [`shift+${cmdOrCtrl}+u`],
        description: 'Attach files',
      },
      {
        keys: [`shift+${cmdOrCtrl}+x`],
        description: 'Strikethrough',
      },
      {
        keys: [`shift+${cmdOrCtrl}+7`],
        description: 'Numbered list',
      },
      {
        keys: [`shift+${cmdOrCtrl}+8`],
        description: 'Bulleted list',
      },
      {
        keys: [`shift+${cmdOrCtrl}+9`],
        description: 'Quote',
      },
    ],
  },
];

function Kbd(props: { shortcut: string; class?: string }) {
  return (
    <span
      class={cn(
        'inline-flex items-center rounded-md px-2 py-1 text-sm uppercase text-ink/60',
        props.class
      )}
    >
      <Hotkey shortcut={props.shortcut} class="flex gap-0.5" lowercase />
    </span>
  );
}

function ShortcutRow(props: { item: ShortcutItem; spacer?: string }) {
  return (
    <div class="group flex min-h-13 items-center justify-between gap-6 py-3 hover:bg-ink/3">
      <span class="min-w-0 text-base text-ink">{props.item.description}</span>
      <div class="flex shrink-0 flex-wrap justify-end items-center gap-2 uppercase">
        <Index each={props.item.keys}>
          {(key, index) => (
            <>
              <Show when={index > 0 && props.spacer}>
                <span class="text-xs lowercase text-ink/40">
                  {props.spacer}
                </span>
              </Show>
              <Kbd shortcut={key()} />
            </>
          )}
        </Index>
      </div>
    </div>
  );
}

function ShortcutSectionComponent(props: { section: ShortcutSection }) {
  return (
    <SettingsSection title={props.section.title}>
      <div class="divide-y divide-ink/5">
        <For each={props.section.items}>
          {(item) => <ShortcutRow item={item} spacer="or" />}
        </For>
      </div>
    </SettingsSection>
  );
}

export function Shortcuts() {
  return (
    <SettingsPage
      title="Keyboard shortcuts"
      description="Quick ways to navigate, search, and work in Macro."
    >
      <For each={shortcutSections}>
        {(section) => <ShortcutSectionComponent section={section} />}
      </For>
    </SettingsPage>
  );
}

/** @vitest-environment jsdom */
import {
  interfaceLanguage,
  interfaceLanguageReady,
  setInterfaceLanguage,
} from '@app/lib/i18n';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, expect, it, onTestFinished, vi } from 'vitest';
import { Dialog } from './Dialog';
import { Dropdown } from './Dropdown';
import { EntityComposer } from './EntityComposer';
import { Layer, LayerScope } from './Layer';
import { Panel } from './Panel';

afterEach(cleanup);

it('keeps an item with a disabled reason reachable, described, and inert', () => {
  const select = vi.fn();
  render(() => (
    <Dropdown open>
      <Dropdown.Trigger>Add</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.Item
          disabledReason="GPT OSS 120B doesn't support images"
          onSelect={select}
        >
          Add photos
        </Dropdown.Item>
        <Dropdown.Item>Add files</Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  ));
  const item = screen.getByRole('menuitem', { name: /Add photos/ });
  expect(item.getAttribute('aria-disabled')).toBe('true');
  expect(item.hasAttribute('data-disabled')).toBe(true);
  const files = screen.getByRole('menuitem', { name: 'Add files' });
  files.focus();
  fireEvent.keyDown(files, { key: 'ArrowUp' });
  expect(document.activeElement).toBe(item);
  const reason = document.getElementById(
    item.getAttribute('aria-describedby') ?? ''
  );
  expect(reason?.textContent).toBe("GPT OSS 120B doesn't support images");
  fireEvent.keyDown(item, { key: 'Enter' });
  fireEvent.click(item);
  expect(select).not.toHaveBeenCalled();
  expect(screen.getByRole('menu')).toBeTruthy();
});

it("writes a multi-select row's Only button in the interface language", async () => {
  const language = interfaceLanguage();
  onTestFinished(() => setInterfaceLanguage(language));
  setInterfaceLanguage('de');
  await interfaceLanguageReady(5000);
  render(() => (
    <Dropdown open>
      <Dropdown.Trigger>Typ</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.MultiSelectItem
          label="Datenbank"
          checked={false}
          onChange={() => {}}
          onOnly={() => {}}
        >
          Datenbank
        </Dropdown.MultiSelectItem>
      </Dropdown.Content>
    </Dropdown>
  ));

  const only = await screen.findByRole('button', {
    name: 'Nur Datenbank auswählen',
  });
  expect(only.textContent).toBe('Nur');
});

it('closes a copy item on select and says it copied', async () => {
  const copy = vi.fn(() => Promise.resolve(true));
  const onOpenChange = vi.fn();
  render(() => (
    <Dropdown open onOpenChange={onOpenChange}>
      <Dropdown.Trigger>Actions</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.CopyItem onCopy={copy}>Copy link</Dropdown.CopyItem>
      </Dropdown.Content>
    </Dropdown>
  ));
  const item = screen.getByRole('menuitem', { name: 'Copy link' });
  item.focus();
  fireEvent.keyDown(item, { key: 'Enter' });
  expect(copy).toHaveBeenCalledOnce();
  await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  await waitFor(() =>
    expect(document.querySelector('[data-copy-announcer]')?.textContent).toBe(
      'Copied'
    )
  );
});

it('does not call disabled copy items', () => {
  const copy = vi.fn();
  render(() => (
    <Dropdown open>
      <Dropdown.Trigger>Actions</Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.CopyItem disabled onCopy={copy}>
          Copy link
        </Dropdown.CopyItem>
      </Dropdown.Content>
    </Dropdown>
  ));
  fireEvent.click(screen.getByRole('menuitem', { name: 'Copy link' }));
  expect(copy).not.toHaveBeenCalled();
});

it.each([
  ['Item', undefined],
  ['Item', 'unless-shift'],
  ['CheckboxItem', undefined],
  ['CheckboxItem', 'unless-shift'],
] as const)(
  'selects a %s (closeOnSelect %s) without creating unowned computations',
  (kind, closeOnSelect) => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const select = vi.fn();
    render(() => (
      <Dropdown open>
        <Dropdown.Trigger>New</Dropdown.Trigger>
        <Dropdown.Content>
          {kind === 'Item' ? (
            <Dropdown.Item closeOnSelect={closeOnSelect} onSelect={select}>
              Task
            </Dropdown.Item>
          ) : (
            <Dropdown.CheckboxItem
              closeOnSelect={closeOnSelect}
              onChange={select}
            >
              Task
            </Dropdown.CheckboxItem>
          )}
        </Dropdown.Content>
      </Dropdown>
    ));
    const item = screen.getByRole(
      kind === 'Item' ? 'menuitem' : 'menuitemcheckbox',
      { name: 'Task' }
    );
    item.focus();
    fireEvent.keyDown(item, { key: 'Enter' });
    expect(select).toHaveBeenCalledOnce();
    const unowned = warn.mock.calls.filter((args) =>
      String(args[0]).includes('computations created outside a `createRoot`')
    );
    warn.mockRestore();
    expect(unowned).toEqual([]);
  }
);

// Portal ancestry, unlike visual z-order, is observable without a layout engine.
it('keeps nested submenu portals in the root menu host', async () => {
  const [open, setOpen] = createSignal(true);
  const host = document.createElement('div');
  document.body.append(host);
  const nextHost = document.createElement('div');
  document.body.append(nextHost);
  const [mount, setMount] = createSignal(host);
  const detachedHost = document.createElement('div');
  try {
    render(() => (
      <Dropdown open={open()} modal={false}>
        <Dropdown.Trigger>Actions</Dropdown.Trigger>
        <Dropdown.Content mount={mount()} aria-label="Root actions">
          <Dropdown.Sub open={open()}>
            <Dropdown.SubTrigger>More actions</Dropdown.SubTrigger>
            <Dropdown.SubContent aria-label="More actions">
              <Dropdown.Sub open={open()}>
                <Dropdown.SubTrigger>Nested actions</Dropdown.SubTrigger>
                <Dropdown.SubContent aria-label="Nested actions">
                  <Dropdown.Item>Last action</Dropdown.Item>
                </Dropdown.SubContent>
              </Dropdown.Sub>
            </Dropdown.SubContent>
          </Dropdown.Sub>
        </Dropdown.Content>
      </Dropdown>
    ));
    expect(
      screen
        .getByRole('menu', { name: 'Actions', hidden: true })
        .closest('[data-layer]')
        ?.getAttribute('data-depth')
    ).toBe('2');
    expect(
      screen
        .getByRole('menu', { name: 'More actions', hidden: true })
        .closest('[data-layer]')
        ?.getAttribute('data-depth')
    ).toBe('3');
    await waitFor(() => {
      expect(
        host.contains(screen.getByRole('menu', { name: 'More actions' }))
      ).toBe(true);
      expect(
        host.contains(screen.getByRole('menu', { name: 'Nested actions' }))
      ).toBe(true);
    });
    setOpen(false);
    expect(
      screen
        .getByRole('button', { name: 'Actions', hidden: true })
        .getAttribute('aria-expanded')
    ).toBe('false');
    setOpen(true);
    await waitFor(() =>
      expect(
        host.contains(screen.getByRole('menu', { name: 'Nested actions' }))
      ).toBe(true)
    );
    setMount(nextHost);
    await waitFor(() => {
      expect(
        nextHost.contains(screen.getByRole('menu', { name: 'More actions' }))
      ).toBe(true);
      expect(
        nextHost.contains(screen.getByRole('menu', { name: 'Nested actions' }))
      ).toBe(true);
    });
    setMount(detachedHost);
    await Promise.resolve();
    document.body.append(detachedHost);
    await waitFor(() =>
      expect(
        detachedHost.contains(
          screen.getByRole('menu', { name: 'Nested actions' })
        )
      ).toBe(true)
    );
  } finally {
    cleanup();
    host.remove();
    nextHost.remove();
    detachedHost.remove();
  }
});

// The portal must retain and update the opener's logical Layer context.
it('keeps portaled menus one layer above a changing opener and honors overrides', async () => {
  const [depth, setDepth] = createSignal<0 | 3>(3);
  const [override, setOverride] = createSignal<2>();
  render(() => (
    <Layer depth={depth()}>
      <Dropdown open modal={false}>
        <Dropdown.Trigger>Layered actions</Dropdown.Trigger>
        <Dropdown.Content depth={override()} aria-label="Layered actions">
          <Dropdown.Sub open>
            <Dropdown.SubTrigger>More layered actions</Dropdown.SubTrigger>
            <Dropdown.SubContent aria-label="More layered actions">
              <Dropdown.Item>Nested action</Dropdown.Item>
            </Dropdown.SubContent>
          </Dropdown.Sub>
        </Dropdown.Content>
      </Dropdown>
    </Layer>
  ));
  const menuDepth = (name: string) =>
    screen
      .getByRole('menu', { name })
      .closest('[data-layer]')
      ?.getAttribute('data-depth');
  await waitFor(() => expect(menuDepth('Layered actions')).toBe('4'));
  expect(menuDepth('More layered actions')).toBe('4');
  setDepth(0);
  await waitFor(() => expect(menuDepth('Layered actions')).toBe('1'));
  expect(menuDepth('More layered actions')).toBe('2');
  setOverride(2);
  await waitFor(() => expect(menuDepth('Layered actions')).toBe('2'));
  expect(menuDepth('More layered actions')).toBe('3');
});

it('measures nested layers from a LayerScope without marking its subtree', async () => {
  render(() => (
    <LayerScope depth={2}>
      <span data-scope-probe />
      <Layer offset={1}>
        <span data-nested-probe />
      </Layer>
      <Dropdown open modal={false}>
        <Dropdown.Trigger>Scoped</Dropdown.Trigger>
        <Dropdown.Content aria-label="Scoped">
          <Dropdown.Item>Item</Dropdown.Item>
        </Dropdown.Content>
      </Dropdown>
    </LayerScope>
  ));
  await waitFor(() =>
    expect(
      screen
        .getByRole('menu', { name: 'Scoped', hidden: true })
        .closest('[data-layer]')
        ?.getAttribute('data-depth')
    ).toBe('3')
  );
  expect(
    document
      .querySelector('[data-nested-probe]')
      ?.closest('[data-layer]')
      ?.getAttribute('data-depth')
  ).toBe('3');
  expect(
    document.querySelector('[data-scope-probe]')?.closest('[data-layer]')
  ).toBeNull();
});

// Each composer is hosted at a different depth: a split panel (1), the
// popover split's depthless Panel in a dialog (0), a project composer dialog
// opened from a pill menu (2), and the template editor dialog inside the
// popover split. Hosts that pin the composer at a split's depth get standard
// menus (depth 2) everywhere in it: the pill row and the rest (editor menus,
// the template selector). The command menu composer (depth 2) omits the pin
// and keeps its menus one step above it. Nothing inside the composer changes
// depth, so nothing changes colour.
const COMPOSER_HOSTS: {
  name: string;
  composerDepth?: 1;
  menuDepth: string;
  surfaceDepth: string;
  host: (composer: () => JSX.Element) => JSX.Element;
}[] = [
  {
    name: 'split panel',
    composerDepth: 1,
    menuDepth: '2',
    surfaceDepth: '1',
    host: (composer) => <Panel depth={1}>{composer()}</Panel>,
  },
  {
    name: 'task composer popover',
    composerDepth: 1,
    menuDepth: '2',
    surfaceDepth: '0',
    host: (composer) => (
      <Dialog open aria-label="New task">
        <Panel>{composer()}</Panel>
      </Dialog>
    ),
  },
  {
    name: 'project composer opened from a pill menu',
    composerDepth: 1,
    menuDepth: '2',
    // Portaled out of the opener's DOM Layer, the dialog paints at depth 0.
    surfaceDepth: '0',
    host: (composer) => (
      <Layer depth={2}>
        <Dialog open aria-label="New project">
          {composer()}
        </Dialog>
      </Layer>
    ),
  },
  {
    name: 'template composer',
    composerDepth: 1,
    menuDepth: '2',
    surfaceDepth: '0',
    // The popover split's Panel around the template editor dialog; the outer
    // popover dialog adds no Layer context, and jsdom can't nest modal dialogs.
    host: (composer) => (
      <Panel>
        <Dialog open aria-label="New task template">
          {composer()}
        </Dialog>
      </Panel>
    ),
  },
  {
    name: 'CRM dialog',
    composerDepth: 1,
    menuDepth: '2',
    surfaceDepth: '0',
    host: (composer) => (
      <Dialog open aria-label="New contact">
        <Panel hideBorder>{composer()}</Panel>
      </Dialog>
    ),
  },
  {
    name: 'command menu composer',
    menuDepth: '3',
    surfaceDepth: '2',
    host: (composer) => <Panel depth={2}>{composer()}</Panel>,
  },
];

for (const {
  name,
  composerDepth,
  menuDepth: expectedMenuDepth,
  surfaceDepth,
  host,
} of COMPOSER_HOSTS) {
  it(`opens every composer menu at the host's standard depth in a ${name}`, async () => {
    // A thunk, so the composer is created inside the host's Layer context.
    render(() =>
      host(() => (
        <EntityComposer.Root depth={composerDepth}>
          <EntityComposer.Body>
            <span data-surface-probe />
            <Dropdown open modal={false}>
              <Dropdown.Trigger>Insert</Dropdown.Trigger>
              <Dropdown.Content aria-label="Insert">
                <Dropdown.Item>Heading</Dropdown.Item>
              </Dropdown.Content>
            </Dropdown>
          </EntityComposer.Body>
          <EntityComposer.Properties>
            <Dropdown open modal={false}>
              <Dropdown.Trigger>Status</Dropdown.Trigger>
              <Dropdown.Content aria-label="Status">
                <Dropdown.Sub open>
                  <Dropdown.SubTrigger>More statuses</Dropdown.SubTrigger>
                  <Dropdown.SubContent aria-label="More statuses">
                    <Dropdown.Item>Blocked</Dropdown.Item>
                  </Dropdown.SubContent>
                </Dropdown.Sub>
              </Dropdown.Content>
            </Dropdown>
          </EntityComposer.Properties>
        </EntityComposer.Root>
      ))
    );
    const menuDepth = (label: string) =>
      screen
        .getByRole('menu', { name: label, hidden: true })
        .closest('[data-layer]')
        ?.getAttribute('data-depth');
    await waitFor(() =>
      expect(menuDepth('Status'), name).toBe(expectedMenuDepth)
    );
    expect(menuDepth('More statuses'), name).toBe(
      String(Number(expectedMenuDepth) + 1)
    );
    expect(menuDepth('Insert'), name).toBe(expectedMenuDepth);

    // Inside the composer, the host's depth (and colour) is unchanged.
    const around = document
      .querySelector('[data-surface-probe]')
      ?.closest('[data-layer]');
    expect(around?.getAttribute('data-depth') ?? '0', name).toBe(surfaceDepth);
  });
}

it('pins a header and footer around the list, with footer items in the menu', () => {
  render(() => (
    <Dropdown open modal={false}>
      <Dropdown.Trigger>Columns</Dropdown.Trigger>
      <Dropdown.Content
        aria-label="Columns"
        header={<input aria-label="Search columns" />}
        footer={<Dropdown.Item>Reset</Dropdown.Item>}
      >
        <Dropdown.Item>Due date</Dropdown.Item>
        <Dropdown.Item>Tags</Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  ));
  const menu = screen.getByRole('menu', { name: 'Columns' });
  const search = screen.getByRole('textbox', { name: 'Search columns' });
  const tags = screen.getByRole('menuitem', { name: 'Tags' });
  const reset = screen.getByRole('menuitem', { name: 'Reset' });
  expect(menu.contains(search) && menu.contains(reset)).toBe(true);
  const list = tags.parentElement;
  expect(list?.contains(search) || list?.contains(reset)).toBe(false);
  tags.focus();
  fireEvent.keyDown(tags, { key: 'ArrowDown' });
  expect(document.activeElement).toBe(reset);
});

const DEFAULT_MENU_CAP =
  'max-h-[min(20rem,var(--kb-popper-content-available-height,100dvh))]';

function openColumnsMenu(menuClass?: string) {
  render(() => (
    <Dropdown open modal={false}>
      <Dropdown.Trigger>Columns</Dropdown.Trigger>
      <Dropdown.Content
        aria-label="Columns"
        class={menuClass}
        header={<input aria-label="Search columns" />}
        footer={<Dropdown.Item>Reset</Dropdown.Item>}
      >
        {Array.from({ length: 30 }, (_, index) => (
          <Dropdown.Item>Column {index + 1}</Dropdown.Item>
        ))}
      </Dropdown.Content>
    </Dropdown>
  ));
  return screen.getByRole('menu', { name: 'Columns' });
}

it('caps the menu at 20rem by default, and a caller max-h class replaces the cap', () => {
  expect(openColumnsMenu().classList.contains(DEFAULT_MENU_CAP)).toBe(true);
  cleanup();
  const menu = openColumnsMenu('max-h-96');
  expect(menu.classList.contains('max-h-96')).toBe(true);
  expect(menu.classList.contains(DEFAULT_MENU_CAP)).toBe(false);
});

// jsdom has no layout; the browser test measures that they stay in view.
it("keeps the header and footer out of a long menu's scrolling list", () => {
  openColumnsMenu();
  const list = screen.getByRole('menuitem', { name: 'Column 1' }).parentElement;
  if (!list) throw new Error('the rows have no list');
  const search = screen.getByRole('textbox', { name: 'Search columns' });
  const reset = screen.getByRole('menuitem', { name: 'Reset' });
  expect(list.contains(search) || list.contains(reset)).toBe(false);
  expect(search.closest('[role="menu"]')).toBe(reset.closest('[role="menu"]'));
});

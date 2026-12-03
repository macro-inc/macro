import '@fontsource-variable/inter';
import '@app/index.css';
import { For } from 'solid-js';
import { render } from 'solid-js/web';
import { TutorialRow, TutorialSidebarItem } from '../views/BlockTutorial';

/** A list that takes the keyboard itself, as the app's lists do. */
function Grid(props: { label: string; rows: string[] }) {
  return (
    <div role="grid" aria-label={props.label} tabIndex={0} class="p-2">
      <For each={props.rows}>
        {(name) => (
          <div role="row">
            <div role="gridcell">{name}</div>
          </div>
        )}
      </For>
    </div>
  );
}

/**
 * Drive's shape: a sidebar group of tutorials beside the files, and a list
 * with its tutorial row pinned above it, as in Tasks.
 */
function Fixture() {
  return (
    <div class="flex gap-6 p-6 text-sm">
      <section aria-label="Drive" class="flex gap-4">
        <aside class="w-56">
          <nav aria-label="Watch tutorial" class="flex flex-col">
            <TutorialSidebarItem tutorial="docs" named />
            <TutorialSidebarItem tutorial="spreadsheets" named />
          </nav>
        </aside>
        <Grid label="Files" rows={['Budget 2026', 'Hiring plan']} />
      </section>
      <section aria-label="Tasks" class="w-[40rem] soup-list">
        <TutorialRow tutorial="tasks" />
        <Grid label="Tasks" rows={['Write the brief', 'Review the plan']} />
      </section>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);

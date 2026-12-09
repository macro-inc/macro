import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectSource } from '../context/projects-context';
import type { ProjectDetail } from '../core/project';
import {
  createShownProjectDelete,
  createShownProjectDeleteHold,
} from './delete-shown-project';

const project: ProjectDetail = {
  id: 'launch',
  name: 'Launch',
  taskIds: [],
  ownerId: 'owner',
  memberIds: [],
  access: 'owner',
  createdAt: '',
  updatedAt: '',
};

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
});

/** Mounts the delete the way a project header does: under a non-keyed Show. */
function showProject(remove: (projectId: string) => Promise<void>) {
  const onDeleted = vi.fn();
  const [shown, setShown] = createSignal<ProjectDetail | undefined>(project);
  let deletion: ReturnType<typeof createShownProjectDelete> | undefined;
  dispose = render(
    () =>
      Show({
        get when() {
          return shown();
        },
        children: (current) => {
          deletion = createShownProjectDelete({
            project: current,
            remove,
            onDeleted,
          });
          return null;
        },
      }),
    document.createElement('div')
  );
  return { deletion: deletion!, onDeleted, hide: () => setShown(undefined) };
}

it('leaves the page once a delete drops the project from its header', async () => {
  const page = showProject(async () => page.hide());

  await page.deletion.run();

  expect(page.onDeleted).toHaveBeenCalledExactlyOnceWith('launch');
});

/**
 * A page's source whose refresh can drop the project, as a delete's does:
 * the read goes back to pending, then answers not found.
 */
function pageSource() {
  const [shown, setShown] = createSignal<ProjectDetail | undefined>(project);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<Error>();
  const source: ProjectSource = {
    project: shown,
    properties: () => [],
    loading,
    error,
    refresh: async () => {},
  };
  const reread = () => {
    setShown(undefined);
    setLoading(true);
  };
  const drop = () => {
    setShown(undefined);
    setLoading(false);
    setError(new Error('initiative not found'));
  };
  return { source, reread, drop };
}

it('keeps the project on the page while its own delete is out', async () => {
  const page = pageSource();
  const answer = Promise.withResolvers<void>();
  const hold = createShownProjectDeleteHold({
    id: () => 'launch',
    source: page.source,
    remove: () => answer.promise,
  });

  const deleting = hold.remove('launch');
  page.reread();

  expect(hold.source.project()).toBe(project);
  expect(hold.source.loading()).toBe(false);
  page.drop();
  expect(hold.source.project()).toBe(project);
  expect(hold.source.error()).toBeUndefined();
  answer.resolve();
  await deleting;
  expect(hold.source.project()).toBe(project);
});

it('lets a refused delete show what the source reads', async () => {
  const page = pageSource();
  const hold = createShownProjectDeleteHold({
    id: () => 'launch',
    source: page.source,
    remove: async () => {
      throw new Error('offline');
    },
  });

  await expect(hold.remove('launch')).rejects.toThrow('offline');
  page.drop();

  expect(hold.source.project()).toBeUndefined();
});

it('holds nothing once the page shows another project', async () => {
  const page = pageSource();
  const [id, setId] = createSignal('launch');
  const hold = createShownProjectDeleteHold({
    id,
    source: page.source,
    remove: async () => page.drop(),
  });

  await hold.remove('launch');
  setId('roadmap');

  expect(hold.source.project()).toBeUndefined();
});

it('shows a deleted project as gone once the page has left it', async () => {
  const page = pageSource();
  const [id, setId] = createSignal('launch');
  const hold = createShownProjectDeleteHold({
    id,
    source: page.source,
    remove: async () => page.drop(),
  });

  await hold.remove('launch');
  setId('roadmap');
  hold.release('launch');
  setId('launch');

  expect(hold.source.project()).toBeUndefined();
  expect(hold.source.error()?.message).toBe('initiative not found');
});

it('keeps a refused delete on the dialog with its reason', async () => {
  const page = showProject(async () => {
    throw new Error('offline');
  });

  await page.deletion.run();

  expect(page.deletion.error()).toBe('offline');
  expect(page.onDeleted).not.toHaveBeenCalled();
});

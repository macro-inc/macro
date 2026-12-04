import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectDetail } from '../core/project';
import { createShownProjectDelete } from './delete-shown-project';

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

it('keeps a refused delete on the dialog with its reason', async () => {
  const page = showProject(async () => {
    throw new Error('offline');
  });

  await page.deletion.run();

  expect(page.deletion.error()).toBe('offline');
  expect(page.onDeleted).not.toHaveBeenCalled();
});

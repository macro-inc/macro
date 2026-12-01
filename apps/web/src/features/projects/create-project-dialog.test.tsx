import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { type ComponentProps, createSignal, type JSX, Show } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectDetail } from './core/project';
import type { ProjectComposerSubmission } from './primitives/create-project';

const composer = vi.hoisted(() => ({
  result: undefined as Promise<ProjectDetail> | undefined,
}));

vi.mock('@ui', () => ({
  Dialog: (props: { open: boolean; children: JSX.Element }) => (
    <Show when={props.open}>
      <div role="dialog">{props.children}</div>
    </Show>
  ),
}));
vi.mock('./projects', () => ({
  Projects: (props: { children: JSX.Element }) => props.children,
}));
// The composer has its own tests; this stands in for its submit contract.
vi.mock('./views/create-project', () => ({
  CreateProject: (
    props: ComponentProps<typeof import('./views/create-project').CreateProject>
  ) => {
    const [name, setName] = createSignal(props.initialDraft?.name ?? '');
    return (
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const submission: ProjectComposerSubmission = {
            draft: {
              name: name(),
              description: '',
              shareWithTeam: true,
              properties: [],
            },
            result: composer.result ?? Promise.reject(new Error('unset')),
          };
          props.onSubmit(submission);
        }}
      >
        <input
          aria-label="Project name"
          value={name()}
          onInput={(event) => setName(event.currentTarget.value)}
        />
        <Show when={props.initialDraft?.error}>
          {(error) => <p role="alert">{error()}</p>}
        </Show>
        <button type="submit">Create Project</button>
        <button type="button" onClick={props.onClose}>
          Close
        </button>
      </form>
    );
  },
}));

import { CreateProjectDialog } from './create-project-dialog';

afterEach(() => {
  cleanup();
  composer.result = undefined;
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const PROJECT: ProjectDetail = {
  id: 'project-1',
  name: 'Roadmap',
  ownerId: 'macro|alice@example.com',
  memberIds: [],
  taskIds: [],
  access: 'owner',
  createdAt: '2026-12-01T00:00:00Z',
  updatedAt: '2026-12-01T00:00:00Z',
};

function renderDialog() {
  const onCreated = vi.fn();
  const onFailed = vi.fn();
  const [open, setOpen] = createSignal(true);
  const view = render(() => (
    <CreateProjectDialog
      open={open()}
      onOpenChange={setOpen}
      onCreated={onCreated}
      onFailed={onFailed}
    />
  ));
  return { ...view, onCreated, onFailed, open };
}

function submit(name: string) {
  fireEvent.input(screen.getByLabelText('Project name'), {
    target: { value: name },
  });
  fireEvent.click(screen.getByText('Create Project'));
}

it('closes and hands over the project once the server creates it', async () => {
  const create = deferred<ProjectDetail>();
  composer.result = create.promise;
  const { onCreated, open } = renderDialog();

  submit('Roadmap');
  // Open until the server answers, so the host can select what it made.
  expect(open()).toBe(true);
  create.resolve(PROJECT);

  await vi.waitFor(() => expect(onCreated).toHaveBeenCalledWith(PROJECT));
  expect(open()).toBe(false);
});

it('closes and hands back its draft with the reason when creation fails', async () => {
  composer.result = Promise.reject(new Error('Name already taken'));
  const { onCreated, onFailed, open } = renderDialog();

  submit('Roadmap');

  await vi.waitFor(() =>
    expect(onFailed).toHaveBeenCalledExactlyOnceWith({
      name: 'Roadmap',
      description: '',
      shareWithTeam: true,
      properties: [],
      error: 'Name already taken',
    })
  );
  expect(open()).toBe(false);
  expect(onCreated).not.toHaveBeenCalled();
});

it('opens with a failed draft and its reason', () => {
  render(() => (
    <CreateProjectDialog
      open
      onOpenChange={() => {}}
      initialDraft={{
        name: 'Roadmap',
        description: '',
        shareWithTeam: true,
        properties: [],
        error: 'Name already taken',
      }}
      onCreated={() => {}}
      onFailed={() => {}}
    />
  ));

  expect(screen.getByRole('alert').textContent).toBe('Name already taken');
  expect(screen.getByLabelText('Project name')).toHaveProperty(
    'value',
    'Roadmap'
  );
});

it('does nothing when dismissed before the server answers', async () => {
  const create = deferred<ProjectDetail>();
  composer.result = create.promise;
  const { onCreated, onFailed, unmount } = renderDialog();

  submit('Roadmap');
  unmount();
  create.resolve(PROJECT);
  await create.promise;
  await Promise.resolve();

  expect(onCreated).not.toHaveBeenCalled();
  expect(onFailed).not.toHaveBeenCalled();
});

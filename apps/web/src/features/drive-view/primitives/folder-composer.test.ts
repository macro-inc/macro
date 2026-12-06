import * as Deferred from 'effect/Deferred';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { DriveFolderCreation } from '../context/drive-services';
import {
  DriveWriteError,
  type DriveWriteOperation,
} from '../core/drive-errors';
import type { FolderOutcome } from '../core/folder-composer';
import { recordingTelemetry } from './drive-telemetry.test-helpers';
import { createFolderComposer } from './folder-composer';

/**
 * Folder creation in memory. Each step is keyed (`create`, `tags`, or a
 * file's name) so a test can refuse it once or hold it until released.
 */
function setup() {
  const log: string[] = [];
  const refusals = new Set<string>();
  const gates = new Map<string, Deferred.Deferred<void>>();
  const step = (key: string, operation: DriveWriteOperation, entry: string) =>
    Effect.gen(function* () {
      const gate = gates.get(key);
      if (gate) yield* Deferred.await(gate);
      if (refusals.delete(key)) {
        return yield* new DriveWriteError({ operation });
      }
      log.push(entry);
    });
  const telemetry = recordingTelemetry();
  const services = Layer.mergeAll(
    Layer.succeed(DriveFolderCreation, {
      create: (name) =>
        step('create', 'create_folder', `create ${name}`).pipe(
          Effect.as('folder-id')
        ),
      saveTags: (id, tags) =>
        step('tags', 'save_tags', `tags ${id} ${JSON.stringify(tags)}`),
      upload: (id, { file }) =>
        step(file.name, 'upload', `upload ${id} ${file.name}`),
    }),
    telemetry.layer
  );
  return {
    services,
    log,
    interactions: telemetry.interactions,
    composer: createRoot(() => createFolderComposer(services)),
    refuseOnce: (key: string) => refusals.add(key),
    hold: (key: string) => {
      const gate = Deferred.makeUnsafe<void>();
      gates.set(key, gate);
      return () => Deferred.doneUnsafe(gate, Effect.void);
    },
  };
}

const upload = (name: string, isFolder = false) => ({
  file: new File(['test'], name),
  isFolder,
});

const failedDraft = (outcome: FolderOutcome | undefined) => {
  if (outcome?.type !== 'failed') throw new Error('Expected a failed draft');
  return outcome.draft;
};

describe('folder composer', () => {
  it('stages contents and tags without creating anything until submit', async () => {
    const { composer, log, interactions } = setup();
    composer.setName('  Design  ');
    composer.setTags({ tags: ['blue'] });
    composer.addFiles([upload('brief.txt'), upload('Assets.zip', true)]);
    expect(log).toEqual([]);

    expect(await composer.submit()?.result).toEqual({
      type: 'created',
      id: 'folder-id',
      name: 'Design',
    });
    expect(log).toEqual([
      'create Design',
      'tags folder-id {"tags":["blue"]}',
      'upload folder-id brief.txt',
      'upload folder-id Assets.zip',
    ]);
    expect(interactions.map((span) => [span.name, span.attributes])).toEqual([
      [
        'drive.folder_compose',
        {
          'drive.files': 2,
          'drive.folder.retry': 0,
          'drive.folder.tags_failed': 0,
          'drive.folder.failed_files': 0,
        },
      ],
    ]);
  });

  it('retries failed contents without creating another folder or reuploading successes', async () => {
    const { composer, services, log, refuseOnce } = setup();
    const folder = upload('Assets.zip', true);
    composer.setName('Design');
    composer.addFiles([upload('brief.txt'), folder]);
    refuseOnce('Assets.zip');

    const failed = failedDraft(await composer.submit()?.result);
    expect(failed.createdId).toBe('folder-id');
    expect(failed.files).toEqual([folder]);

    const retry = createRoot(() => createFolderComposer(services, failed));
    expect(await retry.submit()?.result).toEqual({
      type: 'created',
      id: 'folder-id',
      name: 'Design',
    });
    expect(log).toEqual([
      'create Design',
      'tags folder-id {}',
      'upload folder-id brief.txt',
      'tags folder-id {}',
      'upload folder-id Assets.zip',
    ]);
  });

  it('keeps the draft when creation fails and retries tags on the folder it made', async () => {
    const { composer, services, log, refuseOnce, interactions } = setup();
    composer.setName('Design');
    composer.setTags({ tags: ['blue'] });
    refuseOnce('create');

    const failed = failedDraft(await composer.submit()?.result);
    expect(failed.createdId).toBeUndefined();
    expect(failed.tags).toEqual({ tags: ['blue'] });
    expect(interactions[0].errors).toHaveLength(1);

    refuseOnce('tags');
    const retry = createRoot(() => createFolderComposer(services, failed));
    const tagsFailed = failedDraft(await retry.submit()?.result);
    expect(tagsFailed.createdId).toBe('folder-id');

    const finalRetry = createRoot(() =>
      createFolderComposer(services, tagsFailed)
    );
    expect(await finalRetry.submit()?.result).toEqual({
      type: 'created',
      id: 'folder-id',
      name: 'Design',
    });
    expect(log).toEqual(['create Design', 'tags folder-id {"tags":["blue"]}']);
  });

  it('rejects empty names and concurrent submissions', async () => {
    const { composer, log } = setup();
    expect(composer.submit()).toBeUndefined();

    composer.setName('Design');
    const first = composer.submit();
    expect(composer.submit()).toBeUndefined();
    await first?.result;
    expect(log).toEqual(['create Design', 'tags folder-id {}']);
  });

  it('finishes uploads after the composer is disposed, using its submitted snapshot', async () => {
    const { services, log, hold } = setup();
    const releaseCreate = hold('create');
    const releaseUpload = hold('brief.txt');
    let dispose!: () => void;
    const composer = createRoot((cleanup) => {
      dispose = cleanup;
      return createFolderComposer(services);
    });
    composer.setName('Design');
    composer.addFiles([upload('brief.txt')]);

    const submission = composer.submit();
    dispose();
    composer.setName('Renamed after close');
    releaseCreate();
    releaseUpload();

    expect(await submission?.result).toEqual({
      type: 'created',
      id: 'folder-id',
      name: 'Design',
    });
    expect(log).toEqual([
      'create Design',
      'tags folder-id {}',
      'upload folder-id brief.txt',
    ]);
  });

  it('keeps files and tags when moving to a split, and clears a draft', () => {
    const { composer, services } = setup();
    const file = upload('brief.txt');
    composer.setName('Design');
    composer.setTags({ tags: ['blue'] });
    composer.addFiles([file]);
    const restored = createRoot(() =>
      createFolderComposer(services, composer.snapshot())
    );
    expect(restored.snapshot()).toEqual(composer.snapshot());
    restored.removeFile(file);
    expect(restored.files()).toEqual([]);
    composer.clear();
    expect(composer.snapshot()).toEqual({
      name: '',
      tags: {},
      files: [],
      createdId: undefined,
      error: undefined,
    });
  });
});

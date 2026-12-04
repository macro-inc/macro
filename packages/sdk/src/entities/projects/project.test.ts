import { describe, expect, test } from 'bun:test';
import type { EditProjectV2Data } from '../../../generated/storage/types.gen';
import type { MacroClient } from '../../utils/client';
import { Project } from './project';

function recordingClient(): {
  client: MacroClient;
  requests: Pick<EditProjectV2Data, 'path' | 'body'>[];
} {
  const requests: Pick<EditProjectV2Data, 'path' | 'body'>[] = [];
  const client = {
    storage: {
      editProjectV2: async (request: Pick<EditProjectV2Data, 'path' | 'body'>) => {
        requests.push(request);
        return { data: { success: true } };
      },
    },
  } as unknown as MacroClient;
  return { client, requests };
}

describe('project.move', () => {
  test('moves a project under another, or to the top level with null', async () => {
    const { client, requests } = recordingClient();
    const project = Project.byId(client, 'job-search');

    await project.move(Project.byId(client, 'career'));
    await project.move(null);

    expect(requests).toEqual([
      { path: { id: 'job-search' }, body: { projectParentId: 'career' } },
      { path: { id: 'job-search' }, body: { projectParentId: '' } },
    ]);
  });
});

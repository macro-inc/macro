import { errAsync, okAsync } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { nextAgentPortrait } from '../core/agent-portrait';
import {
  createPortraitAvatarBackfill,
  type PortraitlessAgent,
} from './portrait-avatar-backfill';

const agent = (botId: string): PortraitlessAgent => ({
  botId,
  portrait: nextAgentPortrait(0),
});

function setup(imageFails = false) {
  const [agents, setAgents] = createSignal<PortraitlessAgent[]>([]);
  const file = new File(['png'], 'agent-portrait.png', { type: 'image/png' });
  const imageOf = vi.fn(() =>
    imageFails ? errAsync('render-failed') : okAsync(file)
  );
  const upload = vi.fn(async () => 'https://static.example/portrait');
  const save = vi.fn(async () => undefined);
  const dispose = createRoot((dispose) => {
    createPortraitAvatarBackfill({ agents, imageOf, upload, save });
    return dispose;
  });
  return { setAgents, imageOf, upload, save, dispose };
}

describe('createPortraitAvatarBackfill', () => {
  it('saves each agent its uploaded face once', async () => {
    const { setAgents, upload, save, dispose } = setup();

    setAgents([agent('scout')]);
    await vi.waitFor(() =>
      expect(save).toHaveBeenCalledWith(
        'scout',
        'https://static.example/portrait'
      )
    );

    // The roster reloads before the new picture reaches it.
    setAgents([agent('scout'), agent('writer')]);
    await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(2));
    expect(upload).toHaveBeenCalledTimes(2);
    expect(save).toHaveBeenLastCalledWith(
      'writer',
      'https://static.example/portrait'
    );
    dispose();
  });

  it('saves nothing when the face cannot be drawn', async () => {
    const { setAgents, imageOf, upload, save, dispose } = setup(true);

    setAgents([agent('scout')]);
    await vi.waitFor(() => expect(imageOf).toHaveBeenCalled());
    expect(upload).not.toHaveBeenCalled();
    expect(save).not.toHaveBeenCalled();
    dispose();
  });
});

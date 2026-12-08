import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
import {
  createDraftRefresh,
  RETURN_REFRESH_COOLDOWN_MS,
} from './draft-refresh';

function mount(initial: { unedited: boolean; present: boolean }) {
  const [unedited, setUnedited] = createSignal(initial.unedited);
  const [present, setPresent] = createSignal(initial.present);
  let time = 0;
  const refresh = vi.fn(async () => {});
  const dispose = createRoot((dispose) => {
    createDraftRefresh({ unedited, present, refresh, now: () => time });
    return dispose;
  });
  const comeBack = () => {
    setPresent(false);
    setPresent(true);
  };
  const wait = (ms: number) => {
    time += ms;
  };
  return { refresh, dispose, comeBack, setUnedited, wait };
}

it('reads once when the person comes back to an unedited reply, not on every focus change', () => {
  const reply = mount({ unedited: true, present: true });
  try {
    expect(reply.refresh).not.toHaveBeenCalled();
    reply.comeBack();
    expect(reply.refresh).toHaveBeenCalledOnce();
    reply.wait(RETURN_REFRESH_COOLDOWN_MS - 1);
    reply.comeBack();
    expect(reply.refresh).toHaveBeenCalledOnce();
    reply.wait(1);
    reply.comeBack();
    expect(reply.refresh).toHaveBeenCalledTimes(2);
  } finally {
    reply.dispose();
  }
});

it('never reads for a reply the person edited', () => {
  const reply = mount({ unedited: true, present: true });
  try {
    reply.setUnedited(false);
    reply.comeBack();
    expect(reply.refresh).not.toHaveBeenCalled();
  } finally {
    reply.dispose();
  }
});

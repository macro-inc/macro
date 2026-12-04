import {
  publishSessionTurn,
  resetSessionTurns,
} from '@core/agent-session/session-turn';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  createDraftRefresh,
  RETURN_REFRESH_COOLDOWN_MS,
} from './draft-refresh';

afterEach(resetSessionTurns);

function mount(initial: { unedited: boolean; present: boolean }) {
  const [unedited, setUnedited] = createSignal(initial.unedited);
  const [present, setPresent] = createSignal(initial.present);
  let time = 0;
  const refresh = vi.fn(async () => {});
  const { followRewrite, dispose } = createRoot((dispose) => ({
    ...createDraftRefresh({ unedited, present, refresh, now: () => time }),
    dispose,
  }));
  const comeBack = () => {
    setPresent(false);
    setPresent(true);
  };
  const wait = (ms: number) => {
    time += ms;
  };
  return { refresh, followRewrite, dispose, comeBack, setUnedited, wait };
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

it('reads when a session sent after Rewrite finishes its turn, also while the thread stays in view', () => {
  const reply = mount({ unedited: true, present: true });
  try {
    publishSessionTurn('earlier', 'running');
    reply.followRewrite();
    // Already working at the press: never the session sent from Rewrite.
    publishSessionTurn('earlier', 'stopping');
    publishSessionTurn('earlier', 'idle');
    expect(reply.refresh).not.toHaveBeenCalled();
    publishSessionTurn('rewrite', 'starting');
    publishSessionTurn('rewrite', 'running');
    expect(reply.refresh).not.toHaveBeenCalled();
    publishSessionTurn('rewrite', 'idle');
    expect(reply.refresh).toHaveBeenCalledOnce();
    // A follow-up request in the same session reads again when it finishes.
    publishSessionTurn('rewrite', 'running');
    publishSessionTurn('rewrite', 'idle');
    expect(reply.refresh).toHaveBeenCalledTimes(2);
  } finally {
    reply.dispose();
  }
});

it('ignores other sessions once the one sent from Rewrite has started', () => {
  const reply = mount({ unedited: true, present: true });
  try {
    reply.followRewrite();
    publishSessionTurn('rewrite', 'starting');
    publishSessionTurn('other', 'starting');
    publishSessionTurn('other', 'running');
    publishSessionTurn('other', 'idle');
    expect(reply.refresh).not.toHaveBeenCalled();
    publishSessionTurn('rewrite', 'idle');
    expect(reply.refresh).toHaveBeenCalledOnce();
    publishSessionTurn('other', 'running');
    publishSessionTurn('other', 'idle');
    expect(reply.refresh).toHaveBeenCalledOnce();
  } finally {
    reply.dispose();
  }
});

it('follows the session sent from a second Rewrite instead of the first', () => {
  const reply = mount({ unedited: true, present: true });
  try {
    reply.followRewrite();
    publishSessionTurn('first', 'running');
    publishSessionTurn('first', 'idle');
    expect(reply.refresh).toHaveBeenCalledOnce();
    reply.followRewrite();
    publishSessionTurn('second', 'running');
    publishSessionTurn('first', 'running');
    publishSessionTurn('first', 'idle');
    expect(reply.refresh).toHaveBeenCalledOnce();
    publishSessionTurn('second', 'idle');
    expect(reply.refresh).toHaveBeenCalledTimes(2);
  } finally {
    reply.dispose();
  }
});

it('never reads for a reply the person edited', () => {
  const reply = mount({ unedited: true, present: true });
  try {
    reply.followRewrite();
    reply.setUnedited(false);
    reply.comeBack();
    publishSessionTurn('rewrite', 'running');
    publishSessionTurn('rewrite', 'idle');
    expect(reply.refresh).not.toHaveBeenCalled();
  } finally {
    reply.dispose();
  }
});

it('stops following the session once the reply closes', () => {
  const reply = mount({ unedited: true, present: true });
  reply.followRewrite();
  publishSessionTurn('rewrite', 'running');
  reply.dispose();
  publishSessionTurn('rewrite', 'idle');
  expect(reply.refresh).not.toHaveBeenCalled();
});

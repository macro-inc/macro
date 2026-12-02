/**
 * The broadcast area's context: the harness's broadcasts with the agent's
 * own key, the state file, this process's stop flag, and the notices
 * waiting for a wake. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import type { Base } from '../../context/index.ts';
import { type Notice, type NoticeWake, noticeWake } from './broadcast.ts';
import { macroNoticeEvent } from './config.ts';
import { type Broadcasts, harnessBroadcasts } from './harness.ts';
import { broadcastStateFile, type StateStore, stateStore } from './state.ts';
import { type StopFlag, stop } from './stop.ts';

export type BroadcastPorts = {
  readonly harness: Broadcasts;
  readonly stop: StopFlag;
  readonly store: StateStore;
  /**
   * Hands a notice to its wake, unless it is queued already (a resume and
   * the boot can both ask); resolves once that wake has ended.
   */
  readonly wake: (notice: Notice) => Promise<void>;
};

export const broadcastContext = (
  base: Pick<Base, 'brain' | 'state' | 'join' | 'disk' | 'log'>
) => {
  // Notices go to a source of their own, so a notice's wake carries the
  // `macroNotices` event, and a long wake never holds up the next pull
  // (a stop above all).
  const notices = channel<NoticeWake>('dependent');
  const queued = new Set<string>();
  return behavior()
    .decorate({
      broadcast: {
        harness: harnessBroadcasts({
          brain: base.brain,
          fetch: (request) => fetch(request),
        }),
        stop,
        store: stateStore({
          disk: base.disk,
          file: broadcastStateFile(base),
          log: base.log,
        }),
        wake: async (notice) => {
          if (queued.has(notice.id)) return;
          queued.add(notice.id);
          try {
            await notices.push(noticeWake(notice));
          } finally {
            queued.delete(notice.id);
          }
        },
      } satisfies BroadcastPorts,
    })
    .source({ [macroNoticeEvent]: notices.source });
};

export type BroadcastContext = ContextOf<ReturnType<typeof broadcastContext>>;

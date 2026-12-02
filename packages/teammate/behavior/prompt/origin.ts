/**
 * The "Who woke you" section every wake's request starts with, worded from
 * its origin. The runtime writes it; nothing the agent reads is in it (a
 * channel is named by its id, never its name, which members choose).
 */
import { match } from 'ts-pattern';
import type { Origin, Principal, WakeSource } from '../agent/origin.ts';
import { fill } from './fill.ts';
import access from './origin/access.md' with { type: 'text' };
import agent from './origin/agent.md' with { type: 'text' };
import call from './origin/call.md' with { type: 'text' };
import callWake from './origin/call-wake.md' with { type: 'text' };
import channel from './origin/channel.md' with { type: 'text' };
import chat from './origin/chat.md' with { type: 'text' };
import dm from './origin/dm.md' with { type: 'text' };
import heartbeat from './origin/heartbeat.md' with { type: 'text' };
import introduce from './origin/introduce.md' with { type: 'text' };
import macro from './origin/macro.md' with { type: 'text' };
import member from './origin/member.md' with { type: 'text' };
import notice from './origin/notice.md' with { type: 'text' };
import onBehalf from './origin/on-behalf.md' with { type: 'text' };
import other from './origin/other.md' with { type: 'text' };
import owner from './origin/owner.md' with { type: 'text' };
import schedule from './origin/schedule.md' with { type: 'text' };
import scheduleOwn from './origin/schedule-own.md' with { type: 'text' };
import self from './origin/self.md' with { type: 'text' };
import task from './origin/task.md' with { type: 'text' };
import taskOwn from './origin/task-own.md' with { type: 'text' };
import unverified from './origin/unverified.md' with { type: 'text' };
import whereAccess from './origin/where-access.md' with { type: 'text' };
import whereHeartbeat from './origin/where-heartbeat.md' with { type: 'text' };
import whereIntroduce from './origin/where-introduce.md' with { type: 'text' };
import whereNotice from './origin/where-notice.md' with { type: 'text' };
import whereOther from './origin/where-other.md' with { type: 'text' };
import whereSchedule from './origin/where-schedule.md' with { type: 'text' };
import whereTask from './origin/where-task.md' with { type: 'text' };
import who from './origin/who.md' with { type: 'text' };

/** Who, in words: the kind Macro verified, and who an account acted for. */
export const principalText = (principal: Principal): string =>
  match(principal)
    .with({ kind: 'owner' }, () => fill(owner))
    .with({ kind: 'member' }, { kind: 'agent' }, (account) => {
      const plain = fill(account.kind === 'member' ? member : agent);
      return account.onBehalfOf === undefined
        ? plain
        : fill(onBehalf, { who: plain, id: account.onBehalfOf });
    })
    .with({ kind: 'unverified' }, () => fill(unverified))
    .with({ kind: 'self' }, () => fill(self))
    .with({ kind: 'macro' }, () => fill(macro))
    .exhaustive();

/** Where, in words. */
export const whereText = (source: WakeSource): string =>
  match(source)
    .with({ kind: 'chat' }, (chat) =>
      chat.dm ? fill(dm) : fill(channel, { channel: chat.channelId })
    )
    .with({ kind: 'call' }, () => fill(call))
    .with({ kind: 'heartbeat' }, () => fill(whereHeartbeat))
    .with({ kind: 'task' }, () => fill(whereTask))
    .with({ kind: 'schedule' }, () => fill(whereSchedule))
    .with({ kind: 'introduce' }, () => fill(whereIntroduce))
    .with({ kind: 'accessDecided' }, () => fill(whereAccess))
    .with({ kind: 'notice' }, () => fill(whereNotice))
    .with({ kind: 'other' }, () => fill(whereOther))
    .exhaustive();

const handed = (
  template: string,
  own: string,
  { handedBy }: Pick<Origin, 'handedBy'>
): string =>
  handedBy === undefined
    ? fill(own)
    : fill(template, {
        who: principalText(handedBy.principal),
        where: whereText(handedBy.source),
      });

/** The one line saying who and what woke the agent. */
export const originLine = (origin: Origin): string =>
  match(origin.source)
    .with({ kind: 'chat' }, (source) =>
      fill(chat, {
        where: whereText(source),
        who: principalText(origin.principal),
      })
    )
    .with({ kind: 'heartbeat' }, () => fill(heartbeat))
    .with({ kind: 'task' }, () => handed(task, taskOwn, origin))
    .with({ kind: 'schedule' }, () => handed(schedule, scheduleOwn, origin))
    .with({ kind: 'introduce' }, () => fill(introduce))
    .with({ kind: 'accessDecided' }, () => fill(access))
    .with({ kind: 'notice' }, () => fill(notice))
    .with({ kind: 'call' }, () =>
      fill(callWake, { who: principalText(origin.principal) })
    )
    .with({ kind: 'other' }, ({ event }) => fill(other, { event }))
    .exhaustive();

/** The whole "Who woke you" section. */
export const whoWokeYou = (origin: Origin): string =>
  fill(who, { line: originLine(origin) });

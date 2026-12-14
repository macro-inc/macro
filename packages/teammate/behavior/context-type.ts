/**
 * The agent's full context type, declared directly from each area's ports
 * rather than inferred via `ReturnType<typeof assistant>`. Keeping `Context`
 * flat avoids re-evaluating `assistant()`'s 65-step `Behavior.use` chain on
 * every capability-script type-check (cutting warm check time from ~750ms to
 * ~35ms). `script-checker.test.ts` enforces compile-time lockstep between
 * this type and `ContextOf<Assistant>`.
 */
import type { Agent } from '@macro-inc/muppet/core/agent';
import type { Script as ScriptOf } from '@macro-inc/muppet/core/code';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Boot, Started } from '@macro-inc/muppet/utilities/boot';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import type { SpanReader } from '@macro-inc/muppet/utilities/telemetry';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { CreditsTold } from './agent/budget.ts';
import type { PausedReplies } from './agent/paused.ts';
import type { RestoredCursor } from './agent/restored.ts';
import type { Wakes } from './agent/wakes.ts';
import type { LibraryPorts } from './capabilities/about/library.ts';
import type { AboutPorts } from './capabilities/about/picture.ts';
import type { UsagePorts } from './capabilities/about/usage.ts';
import type { AccountManagerPorts } from './capabilities/account-manager/bridge.ts';
import type { ContactPorts } from './capabilities/approvals/contact.ts';
import type { ApprovalsPorts } from './capabilities/approvals/ports.ts';
import type { BrowserPorts } from './capabilities/browser/context.ts';
import type { TextContext } from './capabilities/browser/fast/text.ts';
import type { LedgerPorts } from './capabilities/calls/context/ledgers.ts';
import type { Share } from './capabilities/calls/context/share.ts';
import type { Voice } from './capabilities/calls/context/voice.ts';
import type { CallsPorts } from './capabilities/calls/context.ts';
import type { CaptchaPorts } from './capabilities/captcha/context.ts';
import type { Shrink } from './capabilities/chat/attachment.ts';
import type { Conversation, Queued } from './capabilities/chat/entry.ts';
import type { History } from './capabilities/chat/history.ts';
import type { Screen } from './capabilities/chat/listen.ts';
import type { Chat } from './capabilities/chat/macro.ts';
import type { Receipts } from './capabilities/chat/receipts.ts';
import type { Typing } from './capabilities/chat/typing.ts';
import type { CredentialsPorts } from './capabilities/credentials/bridge.ts';
import type { FlowsPorts } from './capabilities/flows/context.ts';
import type { Committer } from './capabilities/heartbeat/committer.ts';
import type { HeartbeatPorts } from './capabilities/heartbeat/context.ts';
import type { StuckCheck } from './capabilities/heartbeat/stuck.ts';
import type { Digest } from './capabilities/jobs/digest.ts';
import type { JobStore } from './capabilities/jobs/store.ts';
import type { JobTasks, Synced } from './capabilities/jobs/tasks.ts';
import type { Ended } from './capabilities/jobs/wakes.ts';
import type { CancelJob } from './capabilities/later/cancel.ts';
import type { Post } from './capabilities/later/index.ts';
import type { ListeningCalls } from './capabilities/listening/bridge.ts';
import type {
  MailLedger,
  MailNotice,
} from './capabilities/mailbox/arrivals.ts';
import type { Arrival, Mailbox } from './capabilities/mailbox/macro.ts';
import type { McpPorts } from './capabilities/mcp/index.ts';
import type { Migrations } from './capabilities/migrations/context.ts';
import type { PatchesPorts } from './capabilities/patches/context.ts';
import type { Keeping } from './capabilities/people/keep.ts';
import type { ProfilePorts } from './capabilities/profile/context.ts';
import type { ScreenPorts } from './capabilities/screen/context.ts';
import type { SecretsPorts } from './capabilities/secrets/ports.ts';
import type { Relayed as SelfActivity } from './capabilities/self/activity.ts';
import type {
  BehaviorSettingsPorts,
  VoiceSettingPorts,
} from './capabilities/settings/context.ts';
import type { Skills } from './capabilities/skills/index.ts';
import type { StatusPorts } from './capabilities/status/context.ts';
import type { SteerPorts } from './capabilities/steer/context.ts';
import type { TelemetryRecords } from './capabilities/telemetry/failures.ts';
import type { ToolsConfig } from './capabilities/tools/config.ts';
import type { Random } from './capabilities/tools/secrets.ts';
import type { WorkLogNotePorts } from './capabilities/work-log/context.ts';
import type { Base } from './context/index.ts';
import type { Log } from './context/log.ts';
import type { Batches } from './context/stream.ts';
import type { People, Work } from './contracts.ts';
import type { Pool, Restores } from './events/handlers/later.ts';
import type { Restoring } from './events/handlers/restored.ts';

/** The agent's context: what every capability function, the package's or its own, is given first. */
export type Context = Base & {
  readonly agent: Agent;
  readonly wakes: Wakes;
  readonly callNotes: (channelId: string) => Promise<readonly string[]>;
  readonly paused: PausedReplies & {
    readonly chat: Chat;
    readonly log: Log;
    readonly clock: Clock;
    readonly timeZone: string;
    readonly owner: string;
  };
  readonly restores: Restores;
  readonly restoring: Restoring & {
    readonly replies: PausedReplies;
    readonly credits: CreditsTold;
    readonly cursor: RestoredCursor;
    readonly chat: Chat;
  };
  readonly boot: Boot;
  readonly patches: PatchesPorts;
  readonly commits: Committer;
  readonly wakeDigest: { readonly ended: (run: Ended) => Promise<void> };
  readonly steer: SteerPorts;
  readonly schedules: Schedules;
  readonly status: StatusPorts;
  readonly behaviorSettings: BehaviorSettingsPorts;
  readonly voiceSetting: VoiceSettingPorts;
  readonly contact: ContactPorts;
  readonly approvals: ApprovalsPorts;
  readonly chat: Chat;
  readonly typing: Typing;
  readonly shrinkImage: Shrink;
  readonly readPicture: (path: string) => Promise<Uint8Array<ArrayBuffer>>;
  readonly history: History;
  readonly relevanceScreen: () => Promise<Screen>;
  readonly waiting: Batches<Queued>;
  readonly unanswered: {
    readonly source: Source<Conversation>;
    readonly push: (payload: Conversation) => Promise<void>;
    readonly close: () => void;
  };
  readonly receipts: Receipts;
  readonly profile: ProfilePorts;
  readonly work: Work;
  readonly jobs: JobStore;
  readonly post: Post;
  readonly agentBoot: () => Promise<string | undefined>;
  readonly cancels: CancelJob;
  readonly pool: Pool;
  readonly holds: () => Promise<string | undefined>;
  readonly seen: Map<string, string>;
  readonly tasks: JobTasks;
  readonly synced: Map<string, Synced>;
  readonly timing: Map<string, string>;
  readonly logCancelled: (job: Digest) => Promise<void>;
  readonly startup: { pending?: Pick<Started, 'bootId'> | undefined };
  readonly people: People;
  readonly keeping: Keeping;
  readonly stuckChecks: {
    readonly push: (payload: StuckCheck) => Promise<void>;
  };
  readonly heartbeat: HeartbeatPorts;
  readonly selfActivity: SelfActivity;
  readonly budgetToday: () => Promise<{
    readonly spent: number;
    readonly perDayUsd: number;
    readonly began: Temporal.Instant;
  }>;
  readonly tools: ToolsConfig;
  readonly random: Random;
  readonly calls: CallsPorts;
  readonly ledgers: LedgerPorts;
  readonly share: Share;
  readonly voice: Voice;
  readonly browser: BrowserPorts;
  readonly writeBrowserField: (context: TextContext) => Promise<unknown>;
  readonly captcha: CaptchaPorts;
  readonly flows: FlowsPorts;
  readonly screen: ScreenPorts;
  readonly secrets: SecretsPorts;
  readonly vaultCredentials: CredentialsPorts;
  readonly listenerWakes: () => AsyncIterable<string>;
  readonly accountManager: AccountManagerPorts;
  readonly listening: ListeningCalls;
  readonly listeningWakes: () => AsyncIterable<string>;
  readonly listeningUntil: () => string | undefined;
  readonly mailbox: Mailbox;
  readonly mailLedger: MailLedger;
  readonly mailReceived: (notice: MailNotice) => Promise<void>;
  readonly incomingMail: AsyncGenerator<Arrival, void, undefined>;
  readonly about: AboutPorts;
  readonly usage: UsagePorts;
  readonly library: LibraryPorts;
  readonly mcp: McpPorts;
  readonly migrations: Migrations;
  readonly workLog: WorkLogNotePorts;
  readonly skills: Skills;
  readonly spans: SpanReader;
  readonly telemetryRecords: TelemetryRecords;
};

/** What a script's `main` is given: every script annotates it with this, so `context` is the agent's. */
export type Script = ScriptOf<Context>;

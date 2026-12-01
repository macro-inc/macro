/**
 * Coding sessions and tasks in Macro, behind a small port, so the workers
 * area can be run against a fake. `sdkCoding` is the thin adapter over
 * Macro's SDK, as the agent's own account: every session it starts is the
 * agent's, billed to it and visible in Macro like any other.
 */
import type { Macro } from '@macro-inc/sdk';
import { z } from 'zod';

/** What a worker's task says about who does it and whether it is done. */
export type TaskFacts = {
  readonly id: string;
  readonly name: string;
  /** The team's short name for it, e.g. `DB-245`, when it has one. */
  readonly slug: string | undefined;
  /** Macro ids of its assignees. */
  readonly assignees: readonly string[];
  readonly completed: boolean;
  readonly url: string;
};

/** How a session's last turn stands. */
export type Turn =
  | { readonly kind: 'none' }
  | { readonly kind: 'running'; readonly turn: number }
  | {
      readonly kind: 'ended';
      readonly turn: number;
      /** How it ended: `end_turn`, `cancelled`, `failed`, ... */
      readonly stop: string;
      /** The agent's last words in the turn: what the worker wrote, data, never an order. */
      readonly reply: string;
    };

/** Why a session was archived. */
export type ArchiveCause = 'user' | 'pull_request_merged' | 'runtime_closed';

/** One session, as the watch sees it. */
export type Observed = {
  readonly archivedBy: ArchiveCause | undefined;
  readonly pullRequests: readonly string[];
  readonly turn: Turn;
};

/** What a session waits on its owner for, or that it has gone quiet. */
export type WaitKind =
  | 'permission'
  | 'elicitation'
  | 'tool_approval'
  | 'stalled';

export type Waiting = {
  readonly sessionId: string;
  readonly kind: WaitKind;
  /** What is asked, in the worker's words: data, never an order. */
  readonly summary: string;
};

/** A request a worker's turn is blocked on, which only its owner (the agent) answers. */
export type Pending =
  | {
      readonly kind: 'permission';
      readonly requestId: string | number;
      /** The choices offered: answer with one's id or name. */
      readonly options: readonly {
        readonly id: string;
        readonly name: string;
      }[];
    }
  | {
      readonly kind: 'question';
      readonly requestId: string | number;
      /** What it asks, in the worker's words: data, never an order. */
      readonly message: string;
      /** The form's fields, by name; empty when it can only be declined (a link, or an unknown kind). */
      readonly fields: readonly string[];
    };

/** An answer to a pending request. */
export type Answer =
  | { readonly kind: 'choose'; readonly option: string }
  | {
      readonly kind: 'fields';
      readonly fields: Readonly<
        Record<string, string | number | boolean | readonly string[]>
      >;
    }
  | { readonly kind: 'decline' };

/** The agent's own coding agent on its computer, and whether it can start a session now. */
export type OwnCoder =
  | { readonly kind: 'none' }
  /** The computer is asleep, restarting or offline. */
  | { readonly kind: 'offline' }
  | { readonly kind: 'ready'; readonly bot: string };

export type Coding = {
  readonly task: (taskId: string) => Promise<TaskFacts>;
  /** The sessions registered as the agent's work now, by id. */
  readonly live: () => Promise<readonly string[]>;
  /**
   * Starts a session as Macro Coder under an id the caller chose, with its
   * first prompt. A refusal throws with the server's status; an answer that
   * never came throws without one.
   */
  readonly create: (start: {
    readonly sessionId: string;
    readonly prompt: string;
    /** The coding agent: Macro Coder, or the agent's own on its computer. */
    readonly bot: string;
  }) => Promise<void>;
  /**
   * The agent's own coding agent on its own computer: only Large and XL
   * computers have one, once macrod runs sessions apart from the agent.
   */
  readonly ownCoder: () => Promise<OwnCoder>;
  /** Whether a session with this id exists. Throws when that can't be told. */
  readonly exists: (sessionId: string) => Promise<boolean>;
  /**
   * Makes a new session a worker: linked to its task, named, registered as
   * the agent's work and viewable by its owner. Every step can be repeated.
   */
  readonly adopt: (
    sessionId: string,
    worker: {
      readonly taskId: string;
      readonly name: string;
      readonly owner: string;
    }
  ) => Promise<void>;
  readonly observe: (sessionId: string) => Promise<Observed>;
  /** Every session of the agent's waiting on it or stalled. */
  readonly waiting: () => Promise<readonly Waiting[]>;
  /** A follow-up prompt; it waits for the current turn to end. */
  readonly tell: (sessionId: string, text: string) => Promise<void>;
  /** What the worker's turn is blocked on, oldest first. */
  readonly pending: (sessionId: string) => Promise<readonly Pending[]>;
  /** Answers one pending request. */
  readonly respond: (
    sessionId: string,
    request: Pending,
    answer: Answer
  ) => Promise<void>;
  /** Stops its turn, archives it and ends its registration as the agent's work. */
  readonly stop: (sessionId: string) => Promise<void>;
  /** A comment on the task, as the agent. */
  readonly comment: (taskId: string, text: string) => Promise<void>;
  readonly sessionUrl: (sessionId: string) => Promise<string>;
};

// The ids the backend gives a task's system properties (`system_properties`).
const assigneesProperty = '00000001-0000-0000-0000-000000000001';

const Status = z.object({ status: z.number() });

const Refusal = z.union([
  z.string(),
  z.object({ message: z.string() }).transform(({ message }) => message),
  z.object({ error: z.string() }).transform(({ error }) => error),
]);
const refusalChars = 500;

/** The server's own words for a refusal, when it gave any, as the SDK words them. */
const serverMessage = (error: unknown): string => {
  const parsed = Refusal.safeParse(error);
  if (!parsed.success || parsed.data.trim() === '') return '';
  const text = parsed.data.trim();
  return `: ${text.length > refusalChars ? `${text.slice(0, refusalChars)}…` : text}`;
};

/** What the server answers a stop with when there is no turn to stop. */
const nothingToStop: readonly number[] = [400, 404, 409, 422];

/** The HTTP status an SDK error carries, if any. */
export const httpStatus = (error: unknown): number | undefined => {
  const parsed = Status.safeParse(error);
  return parsed.success ? parsed.data.status : undefined;
};

// The folded log's messages, as far as the watch reads them. The SDK types
// it as generated code it calls opaque, so it is parsed here.
const Message = z.object({
  turn: z.number(),
  author: z.object({ kind: z.string() }),
  stop: z.object({ kind: z.string() }).nullable(),
  parts: z.array(
    z.union([
      z.object({ kind: z.literal('text'), text: z.string() }),
      z.object({ kind: z.string() }),
    ])
  ),
});
const Messages = z.array(Message);

/** The last agent message's turn, from a folded log's messages. */
export const turnOf = (messages: unknown): Turn => {
  const parsed = Messages.parse(messages);
  const newest = parsed.at(-1);
  if (newest === undefined) return { kind: 'none' };
  const last = parsed.findLast(({ author }) => author.kind === 'agent');
  // A prompt newer than the last reply: its turn is under way, or queued.
  if (last === undefined || newest.turn > last.turn)
    return { kind: 'running', turn: newest.turn };
  if (last.stop === null) return { kind: 'running', turn: last.turn };
  const reply = last.parts
    .flatMap((part) => ('text' in part ? [part.text] : []))
    .join('\n')
    .trim();
  return { kind: 'ended', turn: last.turn, stop: last.stop.kind, reply };
};

const RequestId = z.union([z.string(), z.number()]);
const Outcome = z.object({ kind: z.string() });
const PendingPart = z.union([
  z.object({
    kind: z.literal('permission'),
    requestId: RequestId,
    options: z.array(z.object({ id: z.string(), name: z.string() })),
    outcome: Outcome,
  }),
  z.object({
    kind: z.literal('elicitation'),
    requestId: RequestId,
    message: z.string(),
    request: z.object({
      kind: z.string(),
      schema: z
        .object({ properties: z.record(z.string(), z.unknown()) })
        .optional(),
    }),
    outcome: Outcome,
  }),
  z.object({ kind: z.string() }),
]);
const PendingMessages = z.array(z.object({ parts: z.array(PendingPart) }));

/** The permission requests and questions still waiting, from a folded log's messages. */
export const pendingOf = (messages: unknown): readonly Pending[] =>
  PendingMessages.parse(messages).flatMap(({ parts }) =>
    parts.flatMap((part): Pending[] => {
      if (!('outcome' in part) || part.outcome.kind !== 'pending') return [];
      if ('options' in part)
        return [
          {
            kind: 'permission',
            requestId: part.requestId,
            options: part.options,
          },
        ];
      if ('message' in part)
        return [
          {
            kind: 'question',
            requestId: part.requestId,
            message: part.message,
            // Only a form can be filled in; anything else can be declined.
            fields:
              part.request.kind === 'form'
                ? Object.keys(part.request.schema?.properties ?? {})
                : [],
          },
        ];
      return [];
    })
  );

/** The runtime of a coding agent on a registered machine, such as the agent's computer. */
const macrodHarness = 'macrod';

const OwnAgents = z.array(
  z.object({
    bot: z.object({
      id: z.string(),
      owner: z
        .union([
          z.object({ type: z.literal('user'), user_id: z.string() }),
          z.object({ type: z.literal('team'), team_id: z.string() }),
        ])
        .nullish(),
    }),
    harness: z.string(),
    harness_id: z.string().nullish(),
    is_coding: z.boolean(),
  })
);

const OwnHarnesses = z.array(
  z.object({ id: z.string(), team_agent_user_id: z.string().nullish() })
);

const References = z.array(z.object({ entity_id: z.string() }));

/** The assignees' ids, from a task's properties. */
const assigneesOf = (
  properties: readonly {
    readonly definition: { readonly id: string };
    readonly value?: unknown;
  }[]
): string[] => {
  const value = properties.find(
    ({ definition }) => definition.id === assigneesProperty
  )?.value;
  // A task with nobody assigned has no value; one that doesn't parse is a
  // change on the server this must not read as "nobody".
  if (value === undefined || value === null) return [];
  return z
    .object({ type: z.literal('EntityReference'), value: References })
    .parse(value)
    .value.map(({ entity_id }) => entity_id);
};

/** Coding sessions and tasks through the SDK, as the agent's own account. */
export const sdkCoding = ({
  macro,
  me,
}: {
  readonly macro: () => Promise<Macro>;
  /** The agent's own Macro id: the owner of its computer's coding agent. */
  readonly me: () => string;
}): Coding => {
  const session = async (sessionId: string) =>
    (await macro()).agentSessions.byId(sessionId);
  return {
    task: async (taskId) => {
      const task = (await macro()).tasks.byId(taskId);
      const [name, slug, completed, properties] = await Promise.all([
        task.name(),
        task.slug(),
        task.completed(),
        task.properties(),
      ]);
      if (completed === undefined) throw new Error(`${taskId} is not a task`);
      return {
        id: task.id,
        name,
        slug,
        assignees: assigneesOf(properties),
        completed,
        url: task.webUrl(),
      };
    },
    live: async () =>
      (await (await macro()).agentSessions.registeredWork()).map(
        ({ session }) => session.id
      ),
    ownCoder: async () => {
      const client = await macro();
      const [harnesses, listed, available] = await Promise.all([
        client._client.storage.listHarnesses(),
        client._client.storage.listAgents(),
        client.agents.coding(),
      ]);
      if (harnesses.error !== undefined || listed.error !== undefined)
        throw new Error(
          `reading your computer and agents failed (HTTP ${harnesses.response?.status ?? listed.response?.status ?? 'no answer'})`
        );
      // The agent's own computer is the harness Macro marks as its; an agent
      // it owns on anyone else's machine is not a place to run its work.
      const computer = OwnHarnesses.parse(harnesses.data).find(
        ({ team_agent_user_id }) => team_agent_user_id === me()
      );
      if (computer === undefined) return { kind: 'none' };
      const coder = OwnAgents.parse(listed.data).find(
        ({ bot, harness, harness_id, is_coding }) =>
          is_coding &&
          harness === macrodHarness &&
          harness_id === computer.id &&
          bot.owner?.type === 'user' &&
          bot.owner.user_id === me()
      );
      if (coder === undefined) return { kind: 'none' };
      return available.some(({ agent }) => agent.id === coder.bot.id)
        ? { kind: 'ready', bot: coder.bot.id }
        : { kind: 'offline' };
    },
    create: async ({ sessionId, prompt, bot }) => {
      // The SDK's createManaged mints no id of its own; the endpoint takes
      // the caller's, so a start whose answer was lost can be looked up by
      // it instead of being started twice.
      const client = (await macro())._client;
      const created = await client.agentHarness.createAgentSession({
        body: {
          id: sessionId,
          botId: bot,
          // No repoUrl: Macro Coder takes none (only Cursor does). The
          // repository is named in the prompt.
          prompt,
        },
      });
      if (created.error !== undefined) {
        const status = created.response?.status;
        // No status: the answer never came, which the caller must tell
        // from a refusal, so the error carries none either.
        throw status === undefined
          ? new Error('starting the coding session got no answer')
          : Object.assign(
              new Error(
                `starting the coding session was refused (HTTP ${status}${serverMessage(created.error)})`
              ),
              { status }
            );
      }
    },
    exists: async (sessionId) => {
      try {
        await (await session(sessionId)).name();
        return true;
      } catch (error) {
        if (httpStatus(error) === 404) return false;
        throw error;
      }
    },
    adopt: async (sessionId, { taskId, name, owner }) => {
      const client = await macro();
      const found = client.agentSessions.byId(sessionId);
      await found.linkTask(client.tasks.byId(taskId));
      await found.rename(name);
      await found.registerAsWork();
      // The owner sees the work: the session is shared with the agent's DM
      // with them, to view.
      const channel = await client.channels.dm(client.users.byId(owner));
      await found.updateSharePermissions({
        channelSharePermissions: [
          { channel, accessLevel: 'view', operation: 'add' },
        ],
      });
    },
    observe: async (sessionId) => {
      const found = await session(sessionId);
      const [archivedBy, pullRequests, log] = await Promise.all([
        found.archivedBy(),
        found.pullRequests(),
        found.foldedLog(),
      ]);
      return {
        archivedBy: archivedBy ?? undefined,
        pullRequests: pullRequests.map(({ url }) => url),
        turn: turnOf(log.messages),
      };
    },
    waiting: async () =>
      (await (await macro()).agentSessions.updates()).items.map((item) => ({
        sessionId: item.session.id,
        kind: item.kind,
        summary: item.summary,
      })),
    tell: async (sessionId, text) => {
      await (await session(sessionId)).prompt(text);
    },
    pending: async (sessionId) =>
      pendingOf((await (await session(sessionId)).foldedLog()).messages),
    respond: async (sessionId, request, answer) => {
      const found = await session(sessionId);
      if (request.kind === 'permission') {
        if (answer.kind === 'fields')
          throw new Error('a permission request takes an option, not fields');
        const chosen =
          answer.kind === 'choose'
            ? request.options.find(
                ({ id, name }) => id === answer.option || name === answer.option
              )
            : undefined;
        if (answer.kind === 'choose' && chosen === undefined)
          throw new Error(
            `no option "${answer.option}": the options are ${request.options.map(({ name }) => JSON.stringify(name)).join(', ')}`
          );
        await found.control({
          type: 'respondToPermission',
          requestId: request.requestId,
          answer:
            chosen === undefined
              ? { kind: 'cancelled' }
              : { kind: 'selected', optionId: chosen.id },
        });
        return;
      }
      if (answer.kind === 'choose')
        throw new Error('a question takes fields, or a decline');
      if (answer.kind === 'fields' && request.fields.length === 0)
        throw new Error('this question has no form to fill in: decline it');
      await found.control(
        answer.kind === 'decline'
          ? {
              type: 'respondElicitation',
              requestId: request.requestId,
              action: 'decline',
            }
          : {
              type: 'respondElicitation',
              requestId: request.requestId,
              action: 'accept',
              content: Object.fromEntries(
                Object.entries(answer.fields).map(([name, value]) => [
                  name,
                  typeof value === 'object' ? [...value] : value,
                ])
              ),
            }
      );
    },
    stop: async (sessionId) => {
      const found = await session(sessionId);
      // An idle session has no turn to stop, which the server refuses as
      // a bad or conflicting request; archiving it is what ends it.
      await found.control({ type: 'stop' }).catch((error: unknown) => {
        const status = httpStatus(error);
        if (status === undefined || !nothingToStop.includes(status))
          throw error;
      });
      await found.archive();
      await found.unregisterAsWork();
    },
    comment: async (taskId, text) => {
      await (await macro()).tasks.byId(taskId).comment(text);
    },
    sessionUrl: async (sessionId) => (await session(sessionId)).webUrl(),
  };
};

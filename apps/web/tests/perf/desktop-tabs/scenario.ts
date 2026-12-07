// The benchmark's data and the background work, generated the same way on
// every run: fresh users per run (so no earlier run's entities show up in
// lists), deterministic text, and fixed rates.
import type { Session, Stack } from './api';

export const SCENARIO = {
  historyMessagesPerChannel: 600,
  /** Messages per second the second user posts into each busy channel. */
  postsPerSecondPerChannel: 2,
  /** A new prompt on each agent session this often; replies stream ~12 s. */
  chatPromptEveryMs: 30_000,
  replyChunks: 120,
  replyChunkIntervalMs: 100,
  largeDocParagraphs: 2_500,
  /** The collaborator rewrites a paragraph of the large doc this often. */
  collaboratorEditEveryMs: 3_000,
} as const;

const SCRIPT_NAME = 'desktop-tabs-bench-long-reply';

export type TabEntity = {
  kind: 'channel' | 'agent' | 'md';
  id: string;
  name: string;
  /** Text only this tab's content shows; how a switch is seen as painted. */
  marker: string;
  /** The app route (without the /app base), as saved tabs store it. */
  route: string;
};

export type Seeded = {
  runId: string;
  user: Session;
  collaborator: Session;
  /** The six benchmark tabs, in tab order. Tab 1 is the quiet doc. */
  tabs: TabEntity[];
  /** Two more plain docs for the 1..8 tab memory-growth step. */
  extraTabs: TabEntity[];
};

const WORDS =
  'tab channel render signal layout paint frame memory heap worker stream message editor cursor split pane window budget latency queue batch cache sync agent reply token parse style'.split(
    ' '
  );

/** Deterministic filler: the same `seed` gives the same words. */
function sentence(seed: number, words = 14): string {
  const out: string[] = [];
  let state = seed * 2654435761;
  for (let index = 0; index < words; index += 1) {
    state = (state * 1103515245 + 12345) >>> 0;
    out.push(WORDS[state % WORDS.length]);
  }
  const text = out.join(' ');
  return `${text[0].toUpperCase()}${text.slice(1)}.`;
}

function channelMessage(marker: string, index: number): string {
  const body = sentence(index, 8 + (index % 3) * 10);
  if (index % 25 === 0) {
    return `${marker} #${index}\n\n- ${sentence(index + 1, 6)}\n- ${sentence(index + 2, 6)}\n\n\`\`\`\n${sentence(index + 3, 8)}\n\`\`\``;
  }
  return `${marker} #${index}: ${body}`;
}

/** A long markdown reply; `{{marker}}` is filled per chat by the emulator. */
function longReply(): string {
  const parts: string[] = [];
  for (let section = 0; section < 12; section += 1) {
    parts.push(`## {{marker}} section ${section + 1}`);
    parts.push(`{{marker}} ${sentence(section * 7, 40)}`);
    parts.push(
      [1, 2, 3, 4]
        .map((item) => `- ${sentence(section * 7 + item, 10)}`)
        .join('\n')
    );
    if (section % 3 === 0) {
      parts.push(
        `\`\`\`ts\nconst value${section} = ${JSON.stringify(sentence(section, 6))};\n\`\`\``
      );
    }
  }
  return parts.join('\n\n');
}

function largeDoc(marker: string): string {
  const parts = [
    `${marker} large document. Collaborator edits land below.`,
    'Live edit 0: not edited yet.',
  ];
  for (let index = 0; index < SCENARIO.largeDocParagraphs; index += 1) {
    if (index % 50 === 0) parts.push(`## Section ${index / 50 + 1}`);
    if (index % 40 === 7) {
      parts.push(
        `- ${sentence(index, 8)}\n- ${sentence(index + 1, 8)}\n- ${sentence(index + 2, 8)}`
      );
      continue;
    }
    parts.push(sentence(index, 20 + (index % 4) * 8));
  }
  return parts.join('\n\n');
}

function quietDoc(marker: string): string {
  const parts = [`${marker} quiet document. The benchmark types here.`];
  for (let index = 0; index < 20; index += 1)
    parts.push(sentence(1000 + index, 24));
  return parts.join('\n\n');
}

/** Runs `work` over `items` with at most `limit` in flight. */
async function inPool<T>(
  items: T[],
  limit: number,
  work: (item: T) => Promise<void>
) {
  let next = 0;
  const runners = Array.from({ length: limit }, async () => {
    while (next < items.length) {
      const item = items[next];
      next += 1;
      await work(item);
    }
  });
  await Promise.all(runners);
}

async function createChannel(
  stack: Stack,
  owner: Session,
  member: Session,
  name: string
) {
  const channel = await stack.call<{ id: string }>('POST', '/dss/channels', {
    token: owner.token,
    body: {
      channel_type: 'private',
      name,
      participants: [member.userId],
      team_id: null,
    },
  });
  return channel.id;
}

export async function postMessage(
  stack: Stack,
  from: Session,
  channelId: string,
  content: string
) {
  await stack.call('POST', `/dss/messages/channel/${channelId}`, {
    token: from.token,
    body: {
      content,
      mentions: [],
      attachments: [],
      thread_id: null,
      nonce: crypto.randomUUID(),
      notification_policy: 'Silent',
    },
  });
}

async function createDoc(
  stack: Stack,
  owner: Session,
  name: string,
  markdown: string,
  editor?: Session
) {
  const doc = await stack.call<{ documentId: string }>(
    'POST',
    '/dss/documents/create_markdown',
    {
      token: owner.token,
      body: { documentName: name, markdown, projectId: null },
      timeoutMs: 120_000,
    }
  );
  if (editor) {
    await stack.call(
      'PUT',
      `/dss/entities/document/${doc.documentId}/direct-access/${encodeURIComponent(editor.userId)}`,
      { token: owner.token, body: { accessLevel: 'edit' } }
    );
  }
  return doc.documentId;
}

function tab(
  kind: TabEntity['kind'],
  id: string,
  name: string,
  marker: string
): TabEntity {
  return { kind, id, name, marker, route: `/${kind}/${id}` };
}

export async function seed(
  stack: Stack,
  log: (line: string) => void
): Promise<Seeded> {
  const runId = new Date().toISOString().replace(/\D/g, '').slice(0, 14);
  const user = await stack.login(`desktop-tabs-${runId}-a@bench.local`);
  const collaborator = await stack.login(`desktop-tabs-${runId}-b@bench.local`);
  log(`users ${user.email}, ${collaborator.email}`);

  await stack.emulator('PUT', `/_emulator/scripts/${SCRIPT_NAME}`, {
    replies: [
      {
        text: longReply(),
        stream: {
          chunks: SCENARIO.replyChunks,
          interval_ms: SCENARIO.replyChunkIntervalMs,
        },
      },
    ],
    captures: { marker: '(bench-marker-chat-\\d+)' },
  });

  const quietId = await createDoc(
    stack,
    user,
    'Bench quiet doc',
    quietDoc('bench-marker-doc-quiet')
  );
  const largeId = await createDoc(
    stack,
    user,
    'Bench large doc',
    largeDoc('bench-marker-doc-large'),
    collaborator
  );
  const channels: TabEntity[] = [];
  for (const number of [1, 2]) {
    const name = `Bench busy channel ${number}`;
    const id = await createChannel(stack, user, collaborator, name);
    channels.push(tab('channel', id, name, `bench-marker-channel-${number}`));
  }
  // Agent sessions (what the app's AI conversations are now), each opened
  // with a first prompt, so it opens on a long reply.
  const chats: TabEntity[] = [];
  for (const number of [1, 2]) {
    const marker = `bench-marker-chat-${number}`;
    const created = await stack.call<{ session: { id: string } }>(
      'POST',
      '/agent-harness/agent-sessions',
      { token: user.token, body: { prompt: chatPrompt(marker, 0) } }
    );
    chats.push(
      tab('agent', created.session.id, `Bench agent ${number}`, marker)
    );
  }

  // History: most from the collaborator, every fifth from the user.
  for (const channel of channels) {
    const indexes = Array.from(
      { length: SCENARIO.historyMessagesPerChannel },
      (_, index) => index
    );
    await inPool(indexes, 8, (index) =>
      postMessage(
        stack,
        index % 5 === 0 ? user : collaborator,
        channel.id,
        channelMessage(channel.marker, index)
      )
    );
    log(`${channel.name}: ${indexes.length} history messages`);
  }

  const extraTabs: TabEntity[] = [];
  for (const number of [1, 2]) {
    const marker = `bench-marker-doc-extra-${number}`;
    const id = await createDoc(
      stack,
      user,
      `Bench extra doc ${number}`,
      quietDoc(marker)
    );
    extraTabs.push(tab('md', id, `Bench extra doc ${number}`, marker));
  }

  return {
    runId,
    user,
    collaborator,
    tabs: [
      tab('md', quietId, 'Bench quiet doc', 'bench-marker-doc-quiet'),
      channels[0],
      chats[0],
      tab('md', largeId, 'Bench large doc', 'bench-marker-doc-large'),
      channels[1],
      chats[1],
    ],
    extraTabs,
  };
}

function chatPrompt(marker: string, turn: number): string {
  return `${marker} turn ${turn}: write the long report again. [[script:${SCRIPT_NAME}]]`;
}

async function promptChat(
  stack: Stack,
  user: Session,
  chat: TabEntity,
  turn: number
) {
  await stack.call('POST', `/agent-harness/agent-sessions/${chat.id}/control`, {
    token: user.token,
    body: { type: 'prompt', prompt: chatPrompt(chat.marker, turn) },
  });
}

/**
 * The background work: the collaborator posts into both channels, each chat
 * gets a new prompt (whose reply streams for ~12 s) on a fixed period, and
 * the collaborator rewrites a paragraph of the large doc. Failures are
 * counted, not thrown, so one slow request doesn't stop the run.
 */
export class BackgroundLoad {
  private timers: ReturnType<typeof setInterval>[] = [];
  private delays: ReturnType<typeof setTimeout>[] = [];
  private inFlight = new Set<Promise<void>>();
  readonly counts = { posts: 0, prompts: 0, docEdits: 0, failures: 0 };
  private postIndex = SCENARIO.historyMessagesPerChannel;
  private turn = 1;
  private edit = 1;
  private editing = false;

  constructor(
    private readonly stack: Stack,
    private readonly seeded: Seeded
  ) {}

  private track(
    kind: 'posts' | 'prompts' | 'docEdits',
    work: Promise<unknown>
  ) {
    const tracked = this.settle(kind, work);
    this.inFlight.add(tracked);
  }

  private async settle(
    kind: 'posts' | 'prompts' | 'docEdits',
    work: Promise<unknown>
  ) {
    try {
      await work;
      this.counts[kind] += 1;
    } catch {
      this.counts.failures += 1;
    }
  }

  start() {
    const { tabs, user, collaborator } = this.seeded;
    const channels = tabs.filter((entity) => entity.kind === 'channel');
    const chats = tabs.filter((entity) => entity.kind === 'agent');
    const largeDoc = tabs.find(
      (entity) => entity.marker === 'bench-marker-doc-large'
    );

    this.timers.push(
      setInterval(() => {
        const index = this.postIndex;
        this.postIndex += 1;
        for (const channel of channels) {
          this.track(
            'posts',
            postMessage(
              this.stack,
              collaborator,
              channel.id,
              channelMessage(channel.marker, index)
            )
          );
        }
      }, 1000 / SCENARIO.postsPerSecondPerChannel)
    );

    // Chats are prompted half a period apart, so one is usually streaming.
    chats.forEach((chat, position) => {
      const prompt = () => {
        this.track('prompts', promptChat(this.stack, user, chat, this.turn));
        this.turn += 1;
      };
      const offset = setTimeout(
        () => {
          prompt();
          this.timers.push(setInterval(prompt, SCENARIO.chatPromptEveryMs));
        },
        (SCENARIO.chatPromptEveryMs / chats.length) * position
      );
      this.delays.push(offset);
    });

    if (largeDoc) {
      this.timers.push(
        setInterval(() => {
          // One edit at a time: each reads the revision the last one wrote.
          if (this.editing) return;
          this.track('docEdits', this.editLargeDoc(largeDoc.id));
        }, SCENARIO.collaboratorEditEveryMs)
      );
    }
  }

  /** Rewrites the doc's second paragraph as the collaborator. */
  private async editLargeDoc(id: string) {
    this.editing = true;
    try {
      await this.writeLiveEdit(id);
    } finally {
      this.editing = false;
    }
  }

  private async writeLiveEdit(id: string) {
    const path = `/dss/documents/${id}/markdown`;
    const token = this.seeded.collaborator.token;
    const current = await this.stack.call<{
      markdown: string;
      revision: string;
    }>('GET', path, { token });
    const markdown = current.markdown.replace(
      /Live edit \d+:[^\n]*/,
      `Live edit ${this.edit}: ${sentence(this.edit, 10)}`
    );
    this.edit += 1;
    await this.stack.call('PUT', path, {
      token,
      body: { markdown, expectedRevision: current.revision },
      timeoutMs: 120_000,
    });
  }

  async stop() {
    for (const timer of this.timers) clearInterval(timer);
    for (const delay of this.delays) clearTimeout(delay);
    this.timers = [];
    this.delays = [];
    await Promise.all(this.inFlight);
  }
}

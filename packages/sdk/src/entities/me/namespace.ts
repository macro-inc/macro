import type { LoggedEvent } from '../../../generated/agent-harness/types.gen';
import type {
  PortraitBackground,
  PortraitColour,
} from '../../../generated/auth/types.gen';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { StaticImage } from '../images/image';
import type { ProfilePicture } from '../users/profile-picture';
import { User } from '../users/user';

/** How to store an uploaded profile picture. */
export interface UploadProfilePictureOptions {
  /** File name, such as `avatar.png`. */
  fileName: string;
  /** `image/png`, `image/jpeg`, `image/webp` or `image/gif`. */
  contentType: string;
}

/** What to change on the authenticated user's profile. */
export interface UpdateMeOptions {
  /** Display name. The first word becomes the first name. */
  name?: string;
  /**
   * An image from {@link MeNamespace.uploadProfilePicture}. To switch back to
   * an earlier upload without uploading again, pass its handle again, or
   * `macro.images.byId(savedId)`. Setting is throttled to once a second per
   * user; a faster call fails with 429.
   */
  profilePicture?: StaticImage;
}

/** The look an agent teammate's generated face is drawn from. */
export interface AgentPortraitLook {
  colour: PortraitColour;
  background: PortraitBackground;
}

/** What an agent teammate changes on its own profile; what is left out stays. */
export interface UpdateAgentProfileOptions {
  /** Display name. */
  name?: string;
  /** What the agent is responsible for; may be empty. */
  jobDescription?: string;
  /**
   * Its new picture, from {@link MeNamespace.uploadProfilePicture}; `null`
   * removes it.
   */
  picture?: StaticImage | null;
  /**
   * The look `picture` was drawn from, when it is a generated portrait.
   * Only with `picture`; a picture without one has no look.
   */
  portrait?: AgentPortraitLook;
  /**
   * Its call voice, a `model` from {@link MeNamespace.agentVoices} such as
   * `aura-2-thalia-en`; its next call speaks with it.
   */
  voice?: string;
}

/** An agent teammate's profile, as Macro shows it after a change. */
export interface AgentProfile {
  name: string;
  jobDescription: string;
  /** The look its face is drawn from; none for an uploaded picture. */
  portrait?: AgentPortraitLook;
}

/** A voice an agent teammate can speak with on calls. */
export interface AgentVoiceOption {
  /** What {@link UpdateAgentProfileOptions.voice} takes, `aura-2-<voice>-<language>`. */
  model: string;
  /** The provider's name for the voice. */
  name: string;
  /** The provider's accent label. */
  accent: string;
  /** Gender and character tags. */
  tags: string[];
  /** Languages it speaks. */
  languages: string[];
}

/** An agent teammate's model spend over a run of UTC days ending today. */
export interface AgentSpend {
  /** The first UTC day counted, `YYYY-MM-DD`; the last is today. */
  since: string;
  /** Every model call it made, in US cents at provider cost. */
  modelCostCents: number;
  /** The part of `modelCostCents` counted against the AI allowance. */
  countedCostCents: number;
}

/** An agent teammate's owner's time zone, as Macro resolves a person's. */
export interface AgentOwnerTimeZone {
  /** The IANA zone, such as `America/New_York`. */
  timeZone: string;
  /** The default the owner chose in calendar settings, or their primary calendar's. */
  source: 'setting' | 'primaryCalendar';
}

/** What an agent teammate cost lately, as it reads it of itself. */
export interface AgentUsage {
  /** Today, UTC. */
  today: AgentSpend;
  /** The last 7 UTC days, today included. */
  last7Days: AgentSpend;
  /** The last 30 UTC days, today included. */
  last30Days: AgentSpend;
  /** Each of the last 30 UTC days, oldest first; a day without usage is zero. */
  days: { date: string; modelCostCents: number }[];
}

/**
 * The authenticated user's own profile.
 *
 * @routing Use when reading who the user is or changing their own name or profile picture; not looking up other people (`macro.users`).
 */
export class MeNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Upload an image to use as your profile picture. This only stores it; pass
   * the result to {@link MeNamespace.update} to start using it. Pictures can be
   * at most 16 MB, and each user can start 20 uploads an hour (more fail with
   * 429). Keep the returned image, or its `id`, to switch back later.
   *
   * @write
   * @mcp-exclude Takes raw image bytes; MCP calls carry JSON only.
   */
  async uploadProfilePicture(
    data: Blob | Uint8Array<ArrayBuffer>,
    options: UploadProfilePictureOptions,
  ): Promise<StaticImage> {
    const { file_id, upload_url } = unwrap(
      await this.client.auth.createProfilePictureUpload({
        body: {
          file_name: options.fileName,
          content_type: options.contentType,
          size_bytes: data instanceof Blob ? data.size : data.byteLength,
        },
      }),
    );
    const response = await fetch(upload_url, {
      method: 'PUT',
      headers: { 'Content-Type': options.contentType },
      body: data,
    });
    if (!response.ok) {
      throw new MacroError(`image upload failed with ${response.status}`);
    }
    return StaticImage.byId(this.client, file_id);
  }

  /**
   * Your current profile picture, read fresh from the auth service.
   *
   * @returns A `StaticImage` for a picture set through Macro (usable with
   * {@link MeNamespace.update}), an `ExternalProfilePicture` for an older
   * picture stored as a bare URL, or `undefined` if you have none.
   *
   * @readonly
   */
  async profilePicture(): Promise<ProfilePicture | undefined> {
    const { user_id } = unwrap(await this.client.auth.getUserInfo());
    return User.byId(this.client, user_id).profilePicture();
  }

  /**
   * Set your display name and profile picture. Agents should do this after
   * signing in, so teammates can tell who they are working with.
   *
   * @example
   * const image = await macro.me.uploadProfilePicture(bytes, {
   *   fileName: 'avatar.png',
   *   contentType: 'image/png',
   * });
   * await macro.me.update({ name: 'Research Agent', profilePicture: image });
   * // Later, switch back to it from its saved id:
   * await macro.me.update({ profilePicture: macro.images.byId(savedId) });
   *
   * @write
   * @idempotent
   */
  async update(options: UpdateMeOptions): Promise<void> {
    if (options.profilePicture) {
      const fileId = options.profilePicture.id;
      unwrap(
        await this.client.auth.putProfilePictureFile({
          body: { file_id: fileId },
        }),
      );
    }

    const name = options.name?.trim();
    if (name) {
      const [firstName, ...rest] = name.split(/\s+/);
      unwrap(
        await this.client.auth.putUserName({
          // An empty last name clears the old one; null would keep it.
          query: { first_name: firstName, last_name: rest.join(' ') },
        }),
      );
    }
  }

  /**
   * Change an agent teammate's own profile: its name, picture, job
   * description or call voice, at least one. Only for an agent teammate
   * calling with its own key, and only its own record; anyone else is
   * refused (`MacroNotFoundError`). Everyone sees the new name and picture
   * at once; the agent's next call speaks with the new voice.
   *
   * @example
   * const face = await macro.me.uploadProfilePicture(png, {
   *   fileName: 'face.png',
   *   contentType: 'image/png',
   * });
   * await macro.me.updateAgentProfile({
   *   picture: face,
   *   portrait: { colour: 'teal', background: 'dunes' },
   * });
   *
   * @write
   * @idempotent
   * @mcp-exclude Only an agent teammate's own runtime changes its profile.
   */
  async updateAgentProfile(
    options: UpdateAgentProfileOptions,
  ): Promise<AgentProfile> {
    const agent = unwrap(
      await this.client.auth.updateOwnTeamAgent({
        body: {
          name: options.name,
          jobDescription: options.jobDescription,
          ...(options.picture === undefined
            ? {}
            : { avatarUrl: options.picture?.url ?? null }),
          ...(options.portrait === undefined
            ? {}
            : { portrait: options.portrait }),
          voice: options.voice,
        },
      }),
    );
    return {
      name: agent.name,
      jobDescription: agent.jobDescription,
      ...(agent.portrait ? { portrait: agent.portrait } : {}),
    };
  }

  /**
   * What an agent teammate cost lately: its model spend today, over the
   * last 7 and the last 30 UTC days, and on each of those days, in US cents
   * at provider cost, with the part counted against the AI allowance. Only
   * for an agent teammate calling with its own key, and only its own
   * record; anyone else is refused (`MacroNotFoundError`).
   *
   * @readonly
   * @mcp-exclude Only an agent teammate's own runtime reads its own costs.
   */
  async agentUsage(): Promise<AgentUsage> {
    const costs = unwrap(await this.client.auth.getOwnTeamAgentCosts());
    const spend = (period: AgentSpend): AgentSpend => ({
      since: period.since,
      modelCostCents: period.modelCostCents,
      countedCostCents: period.countedCostCents,
    });
    return {
      today: spend(costs.today),
      last7Days: spend(costs.last7Days),
      last30Days: spend(costs.last30Days),
      days: costs.days.map((day) => ({
        date: day.date,
        modelCostCents: day.modelCostCents,
      })),
    };
  }

  /**
   * The time zone of an agent teammate's owner (who invited it while they
   * are on its team, else the team's owner): the default they chose in
   * calendar settings, else their primary calendar's; `undefined` while
   * neither names one. Only the owner sets it, in Macro. Only for an agent
   * teammate calling with its own key; anyone else is refused
   * (`MacroNotFoundError`).
   *
   * @readonly
   * @mcp-exclude Only an agent teammate's own runtime reads its owner's zone.
   */
  async ownerTimeZone(): Promise<AgentOwnerTimeZone | undefined> {
    const { timeZone } = unwrap(
      await this.client.auth.getTeamAgentOwnerTimeZone(),
    );
    if (timeZone === undefined || timeZone === null) return undefined;
    return { timeZone: timeZone.timeZone, source: timeZone.source };
  }

  /**
   * The voices an agent teammate can speak with on calls, for an agent
   * choosing its own (or a team admin).
   *
   * @readonly
   * @mcp-exclude Only an agent teammate's own runtime picks its voice.
   */
  async agentVoices(): Promise<AgentVoiceOption[]> {
    return unwrap(await this.client.agentHarness.getAgentVoices()).map(
      (voice) => ({
        model: voice.model,
        name: voice.name,
        accent: voice.accent,
        tags: voice.tags,
        languages: voice.languages,
      }),
    );
  }

  /**
   * A short WAV of a call voice saying a fixed line, to play to someone
   * choosing a voice, for an agent teammate choosing its own. Send it with
   * `macro.audio.upload()` and `channel.send(text, { audio })`.
   *
   * @readonly
   * @mcp-exclude Only an agent teammate's own runtime picks its voice.
   */
  async agentVoiceSample(
    voice: AgentVoiceOption,
  ): Promise<Uint8Array<ArrayBuffer>> {
    // Read as raw bytes: the spec types the WAV body as a list of numbers.
    const sample: unknown = unwrap(
      await this.client.agentHarness.getAgentVoiceSample({
        path: { model: voice.model },
        parseAs: 'arrayBuffer',
      }),
    );
    if (!(sample instanceof ArrayBuffer))
      throw new MacroError(`no audio sample for ${voice.model}`);
    return new Uint8Array(sample);
  }

  /**
   * Called only by an agent teammate's own runtime, from its scheduler; a
   * program never needs it (schedules report themselves). Says when the
   * agent next has something scheduled (a reminder, a 9:00 wake), or
   * `undefined` when nothing is, so the Macro computer it runs on is awake
   * for it instead of hibernated. A time more than an hour past is ignored.
   * Returns false when no Macro computer runs the caller (an agent on a
   * computer of its own, or a person).
   *
   * @write
   * @idempotent
   * @mcp-exclude Called only by an agent teammate's own runtime, from its scheduler.
   */
  async setNextScheduledWake(at: Date | undefined): Promise<boolean> {
    const recorded = unwrap(
      await this.client.agentHarness.setAgentNextWake({
        body: { at: at === undefined ? null : at.toISOString() },
      }),
    );
    return recorded.recorded;
  }

  /**
   * Called only by an agent teammate's own runtime. Reads the server events
   * that wake it (a message, mail, a person taking control of its computer,
   * restored AI credits), oldest first, at most 100: those after `after`, or
   * after its last {@link ackTeammateEvents} when `after` is undefined. With
   * nothing new it waits up to `waitSeconds` (at most 30) for one, so a
   * runtime can long-poll. Events carry ids, never content; dedupe
   * redelivered ones by `id`.
   *
   * @readonly
   * @mcp-exclude Called only by an agent teammate's own runtime, to pull its events.
   */
  async teammateEvents(
    options: { after?: number; waitSeconds?: number } = {},
  ): Promise<LoggedEvent[]> {
    const page = unwrap(
      await this.client.agentHarness.listTeammateEvents({
        query: { after: options.after, wait: options.waitSeconds },
      }),
    );
    return page.events;
  }

  /**
   * Called only by an agent teammate's own runtime. Says every server event
   * up to `seq` is handled, so it is not delivered again; an older ack never
   * moves the cursor back. Returns the acknowledged seq.
   *
   * @write
   * @idempotent
   * @mcp-exclude Called only by an agent teammate's own runtime, to ack its events.
   */
  async ackTeammateEvents(seq: number): Promise<number> {
    const acked = unwrap(
      await this.client.agentHarness.ackTeammateEvents({ body: { seq } }),
    );
    return acked.ackedSeq;
  }
}

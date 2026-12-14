/**
 * The agent's own profile in Macro: its face, its name, its role and its
 * call voice, changed by the agent itself when someone asks. Each change goes
 * through Macro's update of the agent's own record (the same one its owner's
 * side panel makes), so its owner and everyone else see it at once; a name,
 * role or voice also lands in its repository. Its face is drawn from the
 * same portrait the web app draws (`@macro-inc/agent-portrait`).
 */

import {
  type AgentLook,
  PORTRAIT_BACKGROUNDS,
  PORTRAIT_COLOURS,
  portraitSvg,
} from '@macro-inc/agent-portrait';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { type AnswerContext, deliverPost } from '../chat/index.ts';
import type { Chat } from '../chat/macro.ts';
import type { ProfileContext, ProfilePorts, VoiceOption } from './context.ts';

export type Needs = Pick<Base, 'trace'> & {
  readonly profile: ProfilePorts;
};

/** What changing the voice needs: the voices Macro lists, its update, and an optional local ref refresh. */
export type VoiceNeeds = Pick<Base, 'trace'> & {
  readonly profile: Pick<ProfilePorts, 'voices' | 'update' | 'refreshVoice'>;
};

/** What sending voice samples needs: the voices, their samples, and chat's posting and receipts. */
export type SampleNeeds = Pick<Base, 'trace'> &
  AnswerContext & {
    readonly profile: Pick<ProfilePorts, 'voices' | 'voiceSamples'>;
    readonly chat: Pick<Chat, 'send'>;
  };

const Look = z.object({
  colour: z.enum(PORTRAIT_COLOURS),
  background: z.enum(PORTRAIT_BACKGROUNDS),
});

const ProfileChange = z
  .object({
    portrait: Look.optional(),
    image: z.string().trim().min(1).optional(),
    name: z.string().trim().min(1).optional(),
    role: z.string().optional(),
  })
  .strict()
  .refine(
    (change) => change.portrait === undefined || change.image === undefined,
    'give a portrait or an image, not both'
  )
  .refine(
    (change) => Object.values(change).some((value) => value !== undefined),
    'nothing to change: give a portrait, an image, a name or a role'
  );

/** What changed, as Macro now shows you. */
export type MyProfile = {
  readonly name: string;
  readonly role: string;
  /** The look your face is drawn from; none for an uploaded image. */
  readonly portrait?: AgentLook;
};

/**
 * Change your own face, name or role in Macro, when someone asks you to.
 * Your owner and everyone else see it at once, wherever Macro shows you.
 *
 * - `portrait`: a face drawn like the one you were made with, a colour
 *   (blue, teal, magenta, amber, rose, slate) over a background (waves,
 *   dunes, orbit).
 * - `image`: a picture of your own instead, a file path on your computer or
 *   an `https://` URL; it is cropped to a square.
 * - `name`: your display name; it also becomes the name your commits and
 *   calls use.
 * - `role`: what you are responsible for, as your owner described it at
 *   invite; it may be empty.
 *
 * Give a portrait or an image, not both. Only your own profile changes; ask
 * your owner before changing your name or role on your own initiative.
 */
export const updateMyProfile = (
  context: Needs,
  input: {
    readonly portrait?: AgentLook;
    readonly image?: string;
    readonly name?: string;
    readonly role?: string;
  }
): Promise<MyProfile> =>
  context.trace('agent.profile.update', async (span) => {
    const change = ProfileChange.parse(input);
    span.set('profile.portrait', change.portrait !== undefined);
    span.set('profile.image', change.image !== undefined);
    span.set('profile.rename', change.name !== undefined);
    span.set('profile.role', change.role !== undefined);

    let picture:
      | { readonly png: Uint8Array; readonly look?: AgentLook }
      | undefined;
    if (change.portrait !== undefined) {
      picture = {
        png: await context.profile.draw(portraitSvg(change.portrait)),
        look: change.portrait,
      };
    } else if (change.image !== undefined) {
      picture = { png: await context.profile.square(change.image) };
    }

    const updated = await context.profile.update({
      name: change.name,
      role: change.role,
      picture:
        picture === undefined
          ? undefined
          : {
              image: await context.profile.store(picture.png),
              look: picture.look,
            },
    });
    return {
      name: updated.name,
      role: updated.role,
      ...(updated.portrait === undefined ? {} : { portrait: updated.portrait }),
    };
  });

/**
 * The voices you can speak with on calls, each with a short description
 * (accent and character). Use it before `setVoice`, and to offer someone a
 * few to choose from.
 */
export const listVoices = (context: Needs): Promise<readonly VoiceOption[]> =>
  context.trace('agent.profile.voices', async (span) => {
    const voices = await context.profile.voices();
    span.set('profile.voices', voices.length);
    return voices;
  });

/** The voice a call speaks with: Aura-2, `aura-2-<voice>-<language>`. */
const VoiceModel = z
  .string()
  .max(100)
  .regex(/^aura-2-[a-z]+-[a-z]{2}$/);

/**
 * Change the voice you speak with on calls to `voice`, a `model` from
 * `listVoices` (such as `aura-2-orion-en`), when someone asks. Your next
 * call speaks with the new one (on a call, use its change_voice tool). Resolves
 * once the change is saved where your next call reads it. The same as
 * `setMySetting({ key: 'voice', value })`.
 */
export const setVoice = (
  context: VoiceNeeds,
  input: { readonly voice: string }
): Promise<{ readonly voice: string; readonly model: string }> =>
  context.trace('agent.profile.set_voice', async (span) => {
    const model = VoiceModel.parse(input.voice.trim());
    const known = (await context.profile.voices()).find(
      (voice) => voice.model === model
    );
    if (known === undefined)
      throw new Error(
        `voice: ${model} isn't one of your voices; pick a model from listVoices`
      );
    span.set('profile.voice', model);
    await context.profile.update({ voice: model });
    // Best-effort refresh of refs/remotes/origin/main so mySettings, About and
    // immediate call joins see the updated config/voice.json right away.
    await context.profile.refreshVoice?.().catch(() => undefined);
    return { voice: known.name, model };
  });

/** How many voices one message of samples may hold. */
const mostSamples = 4;

/**
 * Let someone hear a few voices before you change yours: posts one message
 * in `channelId` (their DM with you, usually) with a short sample of each
 * voice in `voices` (models from `listVoices`, at most four) attached as
 * audio they can play inline. `text` introduces them, naming each voice in
 * order so they can answer with one. Then `setVoice` the one they pick.
 */
export const sendVoiceSamples = (
  context: SampleNeeds,
  input: {
    readonly voices: readonly string[];
    readonly channelId: string;
    readonly text: string;
  }
): Promise<{ readonly messageId: string; readonly voices: number }> =>
  context.trace('agent.profile.voice_samples', async (span) => {
    const models = z
      .array(VoiceModel)
      .min(1)
      .max(mostSamples)
      .parse(input.voices.map((voice) => voice.trim()));
    const text = z.string().trim().min(1).parse(input.text);
    const channelId = z.string().trim().min(1).parse(input.channelId);
    const known = new Set(
      (await context.profile.voices()).map((voice) => voice.model)
    );
    const unknown = models.filter((model) => !known.has(model));
    if (unknown.length > 0)
      throw new Error(
        `voices: ${unknown.join(', ')} aren't among your voices; pick models from listVoices`
      );
    span.set('profile.samples', models.length);
    const posted = await deliverPost(context, channelId, async () => {
      const audio = await context.profile.voiceSamples(models);
      return context.chat.send(channelId, text, undefined, audio);
    });
    return { messageId: posted.messageId, voices: models.length };
  });

export const profileModule = module({
  name: 'profile',
  summary:
    'Your own face, name, role and call voice in Macro: change them when someone asks.',
  file: import.meta.path,
  functions: { updateMyProfile, listVoices, sendVoiceSamples, setVoice },
});

export const profileCapabilities = behavior<
  ProfileContext & SampleNeeds
>().capability(profileModule);

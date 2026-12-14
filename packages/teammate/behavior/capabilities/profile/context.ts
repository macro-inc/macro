/**
 * The profile area's context: how the agent draws a picture (sharp), reads
 * one it was given, stores it, and changes its own record in Macro (the
 * SDK's `macro.me`). The only file of the area that touches the network or
 * the disk.
 */
import type { AgentLook } from '@macro-inc/agent-portrait';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { StaticImage } from '@macro-inc/sdk';
import type { Base } from '../../context/index.ts';
import { fetchVoiceMain, voiceGit } from '../calls/voice-file.ts';
import type { Audio } from '../chat/macro.ts';

/** The side of a stored picture: the portrait's, so every face is the same size. */
const pictureSize = 256;
/** A picture bigger than this is refused before it is decoded. */
const maxImageBytes = 16_000_000;
const pictureType = 'image/png';
const pictureName = 'agent-face.png';

/** One voice the agent can speak with on calls. */
export type VoiceOption = {
  /** What `setVoice` takes, `aura-2-<voice>-<language>`. */
  readonly model: string;
  readonly name: string;
  /** Accent and character, in a few words. */
  readonly description: string;
};

/** A change to the agent's own record; what is left out stays. */
export type OwnProfileChange = {
  readonly name?: string;
  readonly role?: string;
  /** A stored picture, and the look it was drawn from when it is a portrait. */
  readonly picture?: { readonly image: StaticImage; readonly look?: AgentLook };
  readonly voice?: string;
};

/** The agent's record as Macro answers after a change. */
export type OwnProfile = {
  readonly name: string;
  readonly role: string;
  readonly portrait?: AgentLook;
};

export type ProfilePorts = {
  /** SVG markup drawn to a PNG of its own size. */
  readonly draw: (svg: string) => Promise<Uint8Array>;
  /** An image at a path or `https://` URL, cropped to a square PNG. */
  readonly square: (source: string) => Promise<Uint8Array>;
  /** Stores a PNG where a profile picture can point. */
  readonly store: (png: Uint8Array) => Promise<StaticImage>;
  readonly update: (change: OwnProfileChange) => Promise<OwnProfile>;
  readonly voices: () => Promise<readonly VoiceOption[]>;
  /**
   * Fetches each listed voice's sample WAV, in order, ready to attach to a
   * chat message through `chat.send`.
   */
  readonly voiceSamples: (
    models: readonly string[]
  ) => Promise<readonly Audio[]>;
  /**
   * Refreshes `refs/remotes/origin/main` after a voice change so `mySettings`,
   * About and immediate call joins read the new `config/voice.json` right away.
   */
  readonly refreshVoice?: () => Promise<void>;
};

const sharpOf = async () => {
  // Loaded on first use: sharp's WebAssembly build replaces the global
  // Worker, which only the processes that draw a picture should pay for.
  const { default: sharp } = await import('sharp');
  return sharp;
};

/** An image's bytes: fetched from an `https://` address, or read from a path (relative to the workspace). */
const imageBytes = async (
  base: Pick<Base, 'join'> & { readonly config: Pick<Base['config'], 'root'> },
  source: string
): Promise<Uint8Array> => {
  if (source.startsWith('https://')) {
    const response = await fetch(source);
    if (!response.ok)
      throw new Error(`image: the address answered ${response.status}`);
    return new Uint8Array(await response.arrayBuffer());
  }
  if (/^[a-z]+:\/\//i.test(source))
    throw new Error('image: give a file path or an https:// address');
  const path = source.startsWith('/')
    ? source
    : base.join(base.config.root, source);
  return Bun.file(path).bytes();
};

export const profilePorts = (
  base: Pick<Base, 'macro' | 'join'> & {
    readonly config: Pick<Base['config'], 'root'>;
  },
  refreshVoice?: () => Promise<void>
): ProfilePorts => ({
  draw: async (svg) => {
    const sharp = await sharpOf();
    return new Uint8Array(await sharp(Buffer.from(svg)).png().toBuffer());
  },
  square: async (source) => {
    const bytes = await imageBytes(base, source);
    if (bytes.byteLength > maxImageBytes)
      throw new Error('image: pictures can be at most 16 MB');
    const sharp = await sharpOf();
    // `limitInputPixels` keeps a decompression bomb from taking the process.
    const squared = await sharp(bytes, {
      limitInputPixels: 40_000_000,
      animated: false,
    })
      .rotate()
      .resize({ width: pictureSize, height: pictureSize, fit: 'cover' })
      .png()
      .toBuffer();
    return new Uint8Array(squared);
  },
  store: async (png) =>
    (await base.macro()).me.uploadProfilePicture(new Uint8Array(png), {
      fileName: pictureName,
      contentType: pictureType,
    }),
  update: async (change) => {
    const updated = await (await base.macro()).me.updateAgentProfile({
      name: change.name,
      jobDescription: change.role,
      picture: change.picture?.image,
      portrait: change.picture?.look,
      voice: change.voice,
    });
    return {
      name: updated.name,
      role: updated.jobDescription,
      ...(updated.portrait === undefined ? {} : { portrait: updated.portrait }),
    };
  },
  voiceSamples: async (models) => {
    const macro = await base.macro();
    const known = await macro.me.agentVoices();
    const audio: Audio[] = [];
    for (const model of models) {
      const voice = known.find((option) => option.model === model);
      if (voice === undefined) throw new Error(`voice: ${model} isn't listed`);
      audio.push({
        bytes: await macro.me.agentVoiceSample(voice),
        fileName: `${voice.name}.wav`,
        contentType: 'audio/wav',
      });
    }
    return audio;
  },
  voices: async () =>
    (await (await base.macro()).me.agentVoices()).map((voice) => ({
      model: voice.model,
      name: voice.name,
      description: [voice.accent, ...voice.tags].join(', '),
    })),
  ...(refreshVoice === undefined ? {} : { refreshVoice }),
});

/** The profile area's context: `profile`, the ports of the agent's own record. */
export const profileContext = (base: Base) => {
  const git = voiceGit(base);
  return behavior<Base>().decorate({
    profile: profilePorts(base, async () => {
      await fetchVoiceMain(git);
    }),
  });
};

export type ProfileContext = ContextOf<ReturnType<typeof profileContext>>;

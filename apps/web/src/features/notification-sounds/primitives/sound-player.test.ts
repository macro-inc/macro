import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createSoundPlayer } from './sound-player';

const oscillators: { onended: (() => void) | null }[] = [];
const contexts: FakeAudioContext[] = [];
const streamDestinations: { stream: object }[] = [];

/** An audio node that remembers what it is connected to. */
type FakeNode = { outputs: Set<object> };
const nodes: FakeNode[] = [];

function fakeNode<T extends object>(extra: T): T & FakeNode {
  const outputs = new Set<object>();
  const node = {
    ...extra,
    outputs,
    connect: vi.fn((target: object) => {
      outputs.add(target);
    }),
    disconnect: vi.fn((target?: object) => {
      if (target) outputs.delete(target);
      else outputs.clear();
    }),
  };
  nodes.push(node);
  return node;
}

/** How many nodes still feed `target`. */
function inputsOf(target: object) {
  return nodes.filter((node) => node.outputs.has(target)).length;
}

class FakeAudioContext extends EventTarget {
  state = 'suspended';
  destination = {};
  currentTime = 0;

  constructor() {
    super();
    contexts.push(this);
  }

  async resume() {
    this.state = 'running';
  }

  async suspend() {
    this.state = 'suspended';
  }

  createGain() {
    const param = {
      setValueAtTime: vi.fn(),
      linearRampToValueAtTime: vi.fn(),
      exponentialRampToValueAtTime: vi.fn(),
    };
    return fakeNode({ gain: param });
  }

  createOscillator() {
    const oscillator = fakeNode({
      type: 'sine',
      frequency: {
        setValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
      },
      onended: null,
      start: vi.fn(),
      stop: vi.fn(),
    });
    oscillators.push(oscillator);
    return oscillator;
  }

  createMediaStreamDestination() {
    const destination = { stream: {} };
    streamDestinations.push(destination);
    return destination;
  }

  async close() {
    this.state = 'closed';
  }
}

const play = vi.fn(async function (this: HTMLMediaElement) {
  Object.defineProperty(this, 'paused', { value: false, configurable: true });
});
const pause = vi.fn(function (this: HTMLMediaElement) {
  Object.defineProperty(this, 'paused', { value: true, configurable: true });
});
const setSinkId = vi.fn(async function (
  this: HTMLMediaElement,
  deviceId: string
) {
  Object.defineProperty(this, 'sinkId', {
    value: deviceId,
    configurable: true,
  });
});

beforeEach(() => {
  vi.stubGlobal('AudioContext', FakeAudioContext);
  vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(play);
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(pause);
  Object.defineProperty(HTMLMediaElement.prototype, 'setSinkId', {
    value: setSinkId,
    configurable: true,
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  play.mockClear();
  pause.mockClear();
  setSinkId.mockClear();
  Reflect.deleteProperty(HTMLMediaElement.prototype, 'setSinkId');
  oscillators.length = 0;
  contexts.length = 0;
  nodes.length = 0;
  streamDestinations.length = 0;
});

/** Ends every tone scheduled so far, as the audio clock reaching its stop. */
function endTones() {
  for (const oscillator of oscillators.splice(0)) oscillator.onended?.();
}

it('creates no audio context until something unlocks or plays', () => {
  const player = createSoundPlayer();
  player.setKeepRunning(true);
  player.setKeepRunning(false);
  expect(contexts).toHaveLength(0);
});

it('suspends once the last tone ends unless kept running', async () => {
  const player = createSoundPlayer();

  await player.play('chime', 1);
  const [context] = contexts;
  expect(context?.state).toBe('running');
  expect(oscillators.length).toBeGreaterThan(0);

  endTones();
  await Promise.resolve();
  expect(context?.state).toBe('suspended');
});

it('stays ready between cues while kept running, then suspends when released', async () => {
  const player = createSoundPlayer();
  player.setKeepRunning(true);

  await player.unlock();
  await player.play('chime', 1);
  endTones();
  await Promise.resolve();
  const [context] = contexts;
  expect(context?.state).toBe('running');

  player.setKeepRunning(false);
  await Promise.resolve();
  expect(context?.state).toBe('suspended');
});

it('lets a sounding cue finish before suspending', async () => {
  const player = createSoundPlayer();
  player.setKeepRunning(true);
  await player.play('chime', 1);
  const [context] = contexts;

  player.setKeepRunning(false);
  await Promise.resolve();
  expect(context?.state).toBe('running');

  endTones();
  await Promise.resolve();
  expect(context?.state).toBe('suspended');
});

it('resumes for the next cue after suspending', async () => {
  const player = createSoundPlayer();
  await player.play('chime', 1);
  endTones();
  await Promise.resolve();
  const [context] = contexts;
  expect(context?.state).toBe('suspended');

  await player.play('chime', 1);
  expect(context?.state).toBe('running');
  expect(contexts).toHaveLength(1);
});

it('plays no media element while no speaker is chosen', async () => {
  // A playing media element takes the iOS audio session and pauses other
  // apps' music, so an ordinary tap must not start one.
  const player = createSoundPlayer(() => null);

  await player.unlock();

  expect(play).not.toHaveBeenCalled();
});

it('routes to the chosen speaker and stops once the call clears it', async () => {
  let speaker: string | null = 'speaker-1';
  const player = createSoundPlayer(() => speaker);

  await player.unlock();

  expect(play).toHaveBeenCalledTimes(1);
  expect(setSinkId).toHaveBeenCalledWith('speaker-1');

  speaker = null;
  await player.syncOutput();

  expect(pause).toHaveBeenCalledTimes(1);
});

it('keeps the chosen speaker stream fed after cues end', async () => {
  // Safari loops the last audio a MediaStream destination received once its
  // last input disconnects, which replayed the join cue's tail as a beep.
  const player = createSoundPlayer(() => 'speaker-1');
  player.setKeepRunning(true);
  const destination = () => streamDestinations[0] ?? {};

  await player.play('call-join', 1);
  expect(oscillators.length).toBeGreaterThan(0);
  endTones();
  await player.play('call-leave', 1);
  endTones();

  expect(streamDestinations).toHaveLength(1);
  expect(inputsOf(destination())).toBe(1);
  // Every cue node is disconnected; only the stream's own input remains.
  expect(nodes.filter((node) => node.outputs.size > 0)).toHaveLength(1);
});

it('pauses the chosen speaker while suspended and restarts it for the next cue', async () => {
  const player = createSoundPlayer(() => 'speaker-1');
  await player.play('call-join', 1);
  endTones();
  await Promise.resolve();
  const [context] = contexts;
  expect(context?.state).toBe('suspended');
  expect(pause).toHaveBeenCalledTimes(1);

  await player.play('call-join', 1);

  expect(context?.state).toBe('running');
  expect(play).toHaveBeenCalledTimes(2);
  expect(oscillators.length).toBeGreaterThan(0);
});

it('pauses the chosen speaker while the OS interrupts audio, then resumes for the next cue', async () => {
  const player = createSoundPlayer(() => 'speaker-1');
  player.setKeepRunning(true);
  await player.play('call-join', 1);
  endTones();
  const [context] = contexts;
  expect(pause).not.toHaveBeenCalled();

  // Safari reports a phone call or Siri taking the device as "interrupted".
  if (context) context.state = 'interrupted';
  context?.dispatchEvent(new Event('statechange'));
  expect(pause).toHaveBeenCalledTimes(1);

  await player.play('call-join', 1);
  expect(context?.state).toBe('running');
  expect(play).toHaveBeenCalledTimes(2);
  expect(oscillators.length).toBeGreaterThan(0);
});

it('starts the speaker a call chooses after audio was unlocked', async () => {
  let speaker: string | null = null;
  const player = createSoundPlayer(() => speaker);
  await player.unlock();

  speaker = 'speaker-1';
  await player.syncOutput();

  expect(play).toHaveBeenCalledTimes(1);
  expect(setSinkId).toHaveBeenCalledWith('speaker-1');
});

/** WebKit changes `state` only when a suspend or resume settles, in order. */
class QueuedStateAudioContext extends FakeAudioContext {
  private queue = Promise.resolve();

  override resume() {
    this.queue = this.queue.then(() => {
      this.state = 'running';
    });
    return this.queue;
  }

  override suspend() {
    this.queue = this.queue.then(() => {
      this.state = 'suspended';
    });
    return this.queue;
  }
}

it('resumes for a cue that arrives while a suspend is still settling', async () => {
  vi.stubGlobal('AudioContext', QueuedStateAudioContext);
  const player = createSoundPlayer();
  await player.play('chime', 1);
  const [context] = contexts;
  const resume = vi.spyOn(context as FakeAudioContext, 'resume');

  // The last tone ends and a suspend starts; the next cue lands before it
  // settles, while the context still reports "running".
  endTones();
  expect(context?.state).toBe('running');
  await player.play('chime', 1);

  expect(resume).toHaveBeenCalled();
  expect(context?.state).toBe('running');
  expect(oscillators.length).toBeGreaterThan(0);
});

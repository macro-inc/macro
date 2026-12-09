import { createRoot, createSignal } from 'solid-js';
import { expect, it } from 'vitest';
import { shareStripFitsBeside } from '../core/call-layout';
import { createCallPin } from '../primitives/create-call-pin';
import { createCallStage } from '../primitives/create-call-stage';

type Person = { identity: string };

function stageFor(options: {
  participants: Person[];
  screens?: Person[];
  speaking?: Person;
  stageSize?: { width: number; height: number };
}) {
  const [localSharing] = createSignal(true);
  const pin = createCallPin<Person>({
    callId: () => 'call-1',
    participants: () => options.participants,
    screens: () => options.screens ?? [],
    screenSharing: localSharing,
  });
  return createCallStage({
    pin: pin as never,
    participants: () => options.participants as never,
    screens: () => (options.screens ?? []) as never,
    screenSharing: localSharing,
    isSpeaking: (participant) => participant === (options.speaking as never),
    localSpeaking: () => true,
    mobile: () => false,
    compact: () => false,
    stageSize: () => options.stageSize ?? { width: 1400, height: 700 },
  });
}

it('keeps the audience on stage while you present, never yourself', () => {
  createRoot((dispose) => {
    const ana = { identity: 'ana' };
    const ben = { identity: 'ben' };
    const stage = stageFor({ participants: [ana, ben], speaking: ben });
    expect(stage.stageTarget()).toBe(ben);
    expect(stage.stripTargets()).toContain('local-share');
    // The teammate on stage fills it; only the others shrink into the strip.
    expect(stage.inFilmstrip(ben as never)).toBe(false);
    expect(stage.inFilmstrip(ana as never)).toBe(true);
    dispose();
  });
});

it("stages a teammate's share over your own", () => {
  createRoot((dispose) => {
    const ana = { identity: 'ana' };
    const stage = stageFor({ participants: [ana], screens: [ana] });
    expect(stage.stageTarget()).toEqual({ share: ana });
    dispose();
  });
});

it('stages your own share when no one else is in the call', () => {
  createRoot((dispose) => {
    expect(stageFor({ participants: [] }).stageTarget()).toBe('local-share');
    dispose();
  });
});

it('puts the strip beside a share on wide stages and below it on tall ones', () => {
  expect(shareStripFitsBeside(1400, 700)).toBe(true);
  expect(shareStripFitsBeside(900, 900)).toBe(false);
  expect(shareStripFitsBeside(0, 0)).toBe(false);
});

it('maximizes your own share when you hide participants while presenting', () => {
  createRoot((dispose) => {
    const ana = { identity: 'ana' };
    const stage = stageFor({ participants: [ana] });
    stage.changeParticipantVisibility(true);
    expect(stage.stageTarget()).toBe('local-share');
    dispose();
  });
});

it('keeps you in the strip beside a share, never floating over it', () => {
  createRoot((dispose) => {
    const ana = { identity: 'ana' };
    const wide = stageFor({ participants: [ana], screens: [ana] });
    expect(wide.sideStrip()).toBe(true);
    expect(wide.stripTargets()).toContain('local');
    const tall = stageFor({
      participants: [ana],
      screens: [ana],
      stageSize: { width: 900, height: 900 },
    });
    expect(tall.stripTargets()).not.toContain('local');
    dispose();
  });
});

import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { ScreenInputEvent } from '../transports/types';
import { createScreenInput } from './screen-input';

describe('createScreenInput keyboard', () => {
  it('types an IME composition once at commit, and passes plain keys and dead keys correctly', () => {
    const sent: ScreenInputEvent[] = [];
    createRoot((dispose) => {
      const input = createScreenInput({
        frame: () => ({ width: 1920, height: 1080 }),
        container: () => ({ width: 960, height: 540 }),
        rotation: () => 0,
        sendsInput: () => true,
        send: (event) => sent.push(event),
        onHandBackHold: () => {},
      });
      const field = document.createElement('textarea');
      const keyDown = (init: KeyboardEventInit & { keyCode?: number }) => {
        const event = new KeyboardEvent('keydown', {
          cancelable: true,
          ...init,
        });
        if (init.keyCode !== undefined)
          Object.defineProperty(event, 'keyCode', { value: init.keyCode });
        input.onKeyDown(event);
        return event;
      };

      // A plain key goes to the guest as a keysym, and stays out of the field.
      const plain = keyDown({ key: 'a', code: 'KeyA' });
      expect(plain.defaultPrevented).toBe(true);
      input.onKeyUp(new KeyboardEvent('keyup', { key: 'a', code: 'KeyA' }));

      // While a Japanese IME composes, its keys stay in the field…
      const composing = keyDown({ key: 'n', code: 'KeyN', isComposing: true });
      expect(composing.defaultPrevented).toBe(false);
      keyDown({ key: 'Process', code: 'KeyI', keyCode: 229 });
      // …and Enter that picks the candidate is no Return for the guest.
      keyDown({ key: 'Enter', code: 'Enter', isComposing: true });
      field.value = '日本';
      const committed = new CompositionEvent('compositionend', {
        data: '日本',
      });
      Object.defineProperty(committed, 'currentTarget', { value: field });
      input.onCompositionEnd(committed);
      expect(field.value).toBe('');

      // A dead key composes too (´ then e gives é).
      expect(keyDown({ key: 'Dead', code: 'Quote' }).defaultPrevented).toBe(
        false
      );

      expect(sent).toEqual([
        { kind: 'key', keysym: 0x61, down: true },
        { kind: 'key', keysym: 0x61, down: false },
        { kind: 'text', text: '日本' },
      ]);
      dispose();
    });
  });

  it("on a Mac: Cmd is Ctrl, keys under Cmd release at once, CapsLock taps, the guest's clipboard pastes when nothing local arrives, and held keys go before a hand-back", async () => {
    vi.useFakeTimers();
    const sent: ScreenInputEvent[] = [];
    await createRoot(async (dispose) => {
      const input = createScreenInput({
        frame: () => ({ width: 1920, height: 1080 }),
        container: () => ({ width: 960, height: 540 }),
        rotation: () => 0,
        sendsInput: () => true,
        send: (event) => sent.push(event),
        onHandBackHold: () => {},
        isMac: true,
      });
      const field = document.createElement('textarea');
      const keyDown = (init: KeyboardEventInit) => {
        const event = new KeyboardEvent('keydown', {
          cancelable: true,
          ...init,
        });
        Object.defineProperty(event, 'currentTarget', { value: field });
        input.onKeyDown(event);
      };

      // Cmd+C on a Mac is Ctrl+C in the Linux guest.
      keyDown({ key: 'Meta', code: 'MetaLeft', metaKey: true });
      keyDown({ key: 'c', code: 'KeyC', metaKey: true });
      // Cmd+V with an empty local clipboard: no paste event arrives, so the
      // guest pastes its own clipboard (Cmd is already down as Ctrl).
      keyDown({ key: 'v', code: 'KeyV', metaKey: true });
      await vi.advanceTimersByTimeAsync(100);
      // macOS sends no keyup for C while Cmd is down: it goes down and up at once.
      expect(sent).toEqual([
        { kind: 'key', keysym: 0xffe3, down: true },
        { kind: 'key', keysym: 0x63, down: true },
        { kind: 'key', keysym: 0x63, down: false },
        { kind: 'key', keysym: 0x76, down: true },
        { kind: 'key', keysym: 0x76, down: false },
      ]);

      sent.length = 0;
      keyDown({
        key: 'Shift',
        code: 'ShiftLeft',
        metaKey: true,
        shiftKey: true,
      });
      // Holding Esc (or the Hand back button) lets go of all of it first.
      input.releaseAll();
      expect(sent).toEqual([
        { kind: 'key', keysym: 0xffe1, down: true },
        { kind: 'key', keysym: 0xffe3, down: false },
        { kind: 'key', keysym: 0xffe1, down: false },
      ]);

      // CapsLock on a Mac: keydown when it turns on, keyup when it turns
      // off; each is one tap in the guest.
      sent.length = 0;
      keyDown({ key: 'CapsLock', code: 'CapsLock' });
      const capsOff = new KeyboardEvent('keyup', {
        key: 'CapsLock',
        code: 'CapsLock',
      });
      input.onKeyUp(capsOff);
      expect(sent).toEqual([
        { kind: 'key', keysym: 0xffe5, down: true },
        { kind: 'key', keysym: 0xffe5, down: false },
        { kind: 'key', keysym: 0xffe5, down: true },
        { kind: 'key', keysym: 0xffe5, down: false },
      ]);
      dispose();
    });
    vi.useRealTimers();
  });

  it('Ctrl+Alt+Shift leaves the keyboard without handing back', () => {
    const sent: ScreenInputEvent[] = [];
    let handedBack = false;
    createRoot((dispose) => {
      const input = createScreenInput({
        frame: () => ({ width: 1920, height: 1080 }),
        container: () => ({ width: 960, height: 540 }),
        rotation: () => 0,
        sendsInput: () => true,
        send: (event) => sent.push(event),
        onHandBackHold: () => {
          handedBack = true;
        },
        isMac: false,
      });
      const field = document.createElement('textarea');
      document.body.append(field);
      field.focus();
      const keyDown = (init: KeyboardEventInit) => {
        const event = new KeyboardEvent('keydown', {
          cancelable: true,
          ...init,
        });
        Object.defineProperty(event, 'currentTarget', { value: field });
        input.onKeyDown(event);
      };
      keyDown({ key: 'Control', code: 'ControlLeft', ctrlKey: true });
      keyDown({ key: 'Alt', code: 'AltLeft', ctrlKey: true, altKey: true });
      keyDown({
        key: 'Shift',
        code: 'ShiftLeft',
        ctrlKey: true,
        altKey: true,
        shiftKey: true,
      });

      expect(document.activeElement).not.toBe(field);
      expect(handedBack).toBe(false);
      // The two modifiers the guest saw go down come back up.
      expect(sent.slice(2)).toEqual([
        { kind: 'key', keysym: 0xffe3, down: false },
        { kind: 'key', keysym: 0xffe9, down: false },
      ]);
      field.remove();
      dispose();
    });
  });

  it("Windows AltGr: the character isn't a Ctrl+Alt shortcut, and AltGr+Shift isn't the release chord", () => {
    const sent: ScreenInputEvent[] = [];
    createRoot((dispose) => {
      const input = createScreenInput({
        frame: () => ({ width: 1920, height: 1080 }),
        container: () => ({ width: 960, height: 540 }),
        rotation: () => 0,
        sendsInput: () => true,
        send: (event) => sent.push(event),
        onHandBackHold: () => {},
        isMac: false,
      });
      const field = document.createElement('textarea');
      document.body.append(field);
      field.focus();
      const keyDown = (init: KeyboardEventInit) => {
        const event = new KeyboardEvent('keydown', {
          cancelable: true,
          ...init,
        });
        Object.defineProperty(event, 'currentTarget', { value: field });
        input.onKeyDown(event);
      };
      // Chrome on Windows: AltGr is a fake left Ctrl, then AltGraph.
      keyDown({ key: 'Control', code: 'ControlLeft', ctrlKey: true });
      keyDown({
        key: 'AltGraph',
        code: 'AltRight',
        ctrlKey: true,
        altKey: true,
        modifierAltGraph: true,
      });
      // AltGr+Shift (Polish Ł): not the release chord.
      keyDown({
        key: 'Shift',
        code: 'ShiftLeft',
        ctrlKey: true,
        altKey: true,
        shiftKey: true,
        modifierAltGraph: true,
      });
      expect(document.activeElement).toBe(field);
      // AltGr+Shift+L types Ł, with the fake Ctrl let go first.
      sent.length = 0;
      keyDown({
        key: 'Ł',
        code: 'KeyL',
        ctrlKey: true,
        altKey: true,
        shiftKey: true,
        modifierAltGraph: true,
      });
      expect(sent).toEqual([
        { kind: 'key', keysym: 0xffe3, down: false },
        { kind: 'key', keysym: 0x01000141, down: true },
      ]);
      field.remove();
      dispose();
    });
  });
});

describe('createScreenInput paste', () => {
  it("puts a paste on the guest's clipboard and pastes it, and says so instead of sending '?' for what that clipboard can't take", () => {
    vi.useFakeTimers();
    const sent: ScreenInputEvent[] = [];
    const refused = vi.fn();
    createRoot((dispose) => {
      const input = createScreenInput({
        frame: () => ({ width: 1920, height: 1080 }),
        container: () => ({ width: 960, height: 540 }),
        rotation: () => 0,
        sendsInput: () => true,
        send: (event) => sent.push(event),
        onHandBackHold: () => {},
        onPasteRefused: refused,
        isMac: false,
      });
      const paste = (text: string) => {
        const event = {
          clipboardData: { getData: () => text },
          preventDefault: vi.fn(),
        };
        input.onPaste(event as unknown as ClipboardEvent);
        return event;
      };

      paste('café');
      expect(sent[0]).toEqual({ kind: 'clipboard', text: 'café' });
      expect(sent.length).toBeGreaterThan(1);
      expect(refused).not.toHaveBeenCalled();

      sent.length = 0;
      const curly = paste('it’s');
      expect(curly.preventDefault).toHaveBeenCalled();
      expect(sent).toEqual([]);
      expect(refused).toHaveBeenCalledTimes(1);
      // Nor does the guest paste its own clipboard instead.
      vi.advanceTimersByTime(1000);
      expect(sent).toEqual([]);
      dispose();
    });
    vi.useRealTimers();
  });
});

/** An input over a 1280x800 frame in a stage the test resizes. */
function stageInput(initial: { width: number; height: number }) {
  return createRoot((dispose) => {
    const [container, setContainer] = createSignal(initial);
    const input = createScreenInput({
      frame: () => ({ width: 1280, height: 800 }),
      container,
      rotation: () => 0,
      sendsInput: () => false,
      send: () => {},
      onHandBackHold: () => {},
    });
    return { input, setContainer, dispose };
  });
}

describe('createScreenInput fillStage', () => {
  it('fills a portrait stage and fits a landscape one as the stage resizes, until the person sets the view', () => {
    const { input, setContainer, dispose } = stageInput({
      width: 0,
      height: 0,
    });
    input.fillStage();

    // Not measured yet: nothing to fill.
    expect(input.viewport()).toEqual({ zoom: 1, panX: 0, panY: 0 });

    // A phone in portrait: the picture covers the stage, top-left in view.
    setContainer({ width: 390, height: 600 });
    expect(input.pictureBox()).toEqual({
      left: 0,
      top: 0,
      width: 390,
      height: 600,
    });
    expect(input.viewport().zoom).toBeCloseTo(600 / 800 / (390 / 1280));

    // Turned to landscape: the whole picture again.
    setContainer({ width: 600, height: 300 });
    expect(input.viewport()).toEqual({ zoom: 1, panX: 0, panY: 0 });

    // Back to portrait, a taller stage: filled for its new size.
    setContainer({ width: 390, height: 700 });
    expect(input.pictureBox()?.height).toBe(700);

    // Once the person zooms, a resize leaves their view alone.
    input.zoomBy(1.5);
    const chosen = input.viewport();
    setContainer({ width: 390, height: 650 });
    expect(input.viewport()).toEqual(chosen);
    dispose();
  });

  it('stops following the stage once the person picks Fit', () => {
    const { input, setContainer, dispose } = stageInput({
      width: 390,
      height: 600,
    });
    input.fillStage();
    expect(input.viewport().zoom).toBeGreaterThan(1);

    input.fit();
    setContainer({ width: 390, height: 700 });
    expect(input.viewport()).toEqual({ zoom: 1, panX: 0, panY: 0 });
    dispose();
  });
});

/** A pointer event on `target`, as the viewer's input surface gets it. */
function pointer(
  type: string,
  target: HTMLElement,
  init: {
    kind: 'mouse' | 'touch';
    x: number;
    y: number;
    buttons: number;
    time: number;
  }
) {
  const event = new MouseEvent(type, {
    cancelable: true,
    clientX: init.x,
    clientY: init.y,
    buttons: init.buttons,
  });
  Object.defineProperty(event, 'pointerId', { value: 1 });
  Object.defineProperty(event, 'pointerType', { value: init.kind });
  Object.defineProperty(event, 'currentTarget', { value: target });
  Object.defineProperty(event, 'timeStamp', { value: init.time });
  // jsdom has no PointerEvent; the handlers read only these fields.
  return event as PointerEvent;
}

describe('createScreenInput while watching with Take over on offer', () => {
  function setup(offers: () => boolean) {
    const sent: ScreenInputEvent[] = [];
    const asked = vi.fn();
    const surface = document.createElement('div');
    surface.setPointerCapture = () => {};
    let input!: ReturnType<typeof createScreenInput>;
    const dispose = createRoot((dispose) => {
      input = createScreenInput({
        frame: () => ({ width: 1920, height: 1080 }),
        container: () => ({ width: 960, height: 540 }),
        rotation: () => 0,
        sendsInput: () => false,
        send: (event) => sent.push(event),
        onHandBackHold: () => {},
        offersTakeOver: offers,
        onWatcherInput: asked,
      });
      return dispose;
    });
    const click = (kind: 'mouse' | 'touch', time = 0) => {
      const at = { kind, x: 100, y: 50 };
      input.onPointerDown(
        pointer('pointerdown', surface, { ...at, buttons: 1, time })
      );
      input.onPointerUp(
        pointer('pointerup', surface, { ...at, buttons: 0, time: time + 40 })
      );
    };
    const key = (init: KeyboardEventInit) => {
      const event = new KeyboardEvent('keydown', { cancelable: true, ...init });
      input.onKeyDown(event);
      return event;
    };
    return { sent, asked, click, key, dispose, input };
  }

  it('a click asks at once, and reaches nothing', () => {
    const { sent, asked, click, dispose } = setup(() => true);
    click('mouse');
    expect(asked).toHaveBeenCalledOnce();
    expect(sent).toEqual([]);
    dispose();
  });

  it('a tap asks once it is not the start of a double tap; a double tap only zooms', () => {
    vi.useFakeTimers();
    const { asked, click, dispose } = setup(() => true);
    click('touch');
    vi.advanceTimersByTime(299);
    expect(asked).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(asked).toHaveBeenCalledOnce();

    vi.advanceTimersByTime(1000);
    click('touch', 1000);
    click('touch', 1150);
    vi.advanceTimersByTime(1000);
    expect(asked).toHaveBeenCalledOnce();
    dispose();
    vi.useRealTimers();
  });

  it('a typed key asks and goes nowhere; shortcuts, Tab, Esc and modifiers do not ask', () => {
    const { sent, asked, key, dispose } = setup(() => true);
    for (const init of [
      { key: 'Tab' },
      { key: 'Escape' },
      { key: 'Shift' },
      { key: 'c', ctrlKey: true },
      { key: 'k', metaKey: true },
    ])
      expect(key(init).defaultPrevented).toBe(false);
    expect(asked).not.toHaveBeenCalled();

    expect(key({ key: 'h', code: 'KeyH' }).defaultPrevented).toBe(true);
    expect(key({ key: 'Enter', code: 'Enter' }).defaultPrevented).toBe(true);
    expect(asked).toHaveBeenCalledTimes(2);
    // A held key repeats: that's the key already asked about.
    key({ key: 'Enter', code: 'Enter', repeat: true });
    expect(asked).toHaveBeenCalledTimes(2);
    expect(sent).toEqual([]);
    dispose();
  });

  test('an AltGr character (Ctrl+Alt on Windows) and an input method commit ask too', () => {
    const { sent, asked, dispose, input } = setup(() => true);
    const altGr = new KeyboardEvent('keydown', {
      key: '@',
      code: 'KeyQ',
      ctrlKey: true,
      altKey: true,
      cancelable: true,
    });
    Object.defineProperty(altGr, 'getModifierState', {
      value: (name: string) => name === 'AltGraph',
    });
    input.onKeyDown(altGr);
    expect(asked).toHaveBeenCalledOnce();

    const field = document.createElement('textarea');
    field.value = '日本';
    const committed = new CompositionEvent('compositionend', { data: '日本' });
    Object.defineProperty(committed, 'currentTarget', { value: field });
    input.onCompositionEnd(committed);
    expect(asked).toHaveBeenCalledTimes(2);
    expect(field.value).toBe('');
    expect(sent).toEqual([]);
    dispose();
  });

  it('asks nothing when Take over is not on offer (someone drives, or no Manage)', () => {
    const { asked, click, key, dispose } = setup(() => false);
    click('mouse');
    expect(key({ key: 'h', code: 'KeyH' }).defaultPrevented).toBe(false);
    expect(asked).not.toHaveBeenCalled();
    dispose();
  });
});

describe('createScreenInput copying out of the guest', () => {
  it("copies in the guest as typed and says so once per press, on a Mac's Cmd too", () => {
    for (const isMac of [false, true]) {
      const sent: ScreenInputEvent[] = [];
      const copies = vi.fn();
      createRoot((dispose) => {
        const input = createScreenInput({
          frame: () => ({ width: 1920, height: 1080 }),
          container: () => ({ width: 960, height: 540 }),
          rotation: () => 0,
          sendsInput: () => true,
          send: (event) => sent.push(event),
          onHandBackHold: () => {},
          onCopy: copies,
          isMac,
        });
        const modifier = isMac
          ? { key: 'Meta', code: 'MetaLeft', metaKey: true }
          : { key: 'Control', code: 'ControlLeft', ctrlKey: true };
        const held = isMac ? { metaKey: true } : { ctrlKey: true };
        const key = (init: KeyboardEventInit) =>
          input.onKeyDown(
            new KeyboardEvent('keydown', { cancelable: true, ...init })
          );
        key(modifier);
        key({ key: 'c', code: 'KeyC', ...held });
        key({ key: 'c', code: 'KeyC', repeat: true, ...held });
        key({ key: 'x', code: 'KeyX', ...held });
        key({ key: 'v', code: 'KeyV', ...held });
        key({ key: 'a', code: 'KeyA', ...held });

        expect(copies).toHaveBeenCalledTimes(2);
        // The guest's Ctrl+C reached it.
        expect(sent).toContainEqual({ kind: 'key', keysym: 0x63, down: true });
        dispose();
      });
    }
  });
});

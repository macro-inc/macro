import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createDistancePointerSensor } from './create-distance-pointer-sensor';

const mock = vi.hoisted(() => {
  let activator: ((event: MouseEvent, id: string | number) => void) | undefined;
  let sensorId: string | null = null;
  let draggable: object | null = null;
  const actions = {
    addSensor: vi.fn(
      (sensor: { activators: { mousedown: typeof activator } }) => {
        activator = sensor.activators.mousedown;
      }
    ),
    removeSensor: vi.fn(),
    sensorStart: vi.fn((id: string) => {
      sensorId = id;
    }),
    sensorMove: vi.fn(),
    detectCollisions: vi.fn(),
    sensorEnd: vi.fn(() => {
      sensorId = null;
    }),
    dragStart: vi.fn(() => {
      draggable = {};
    }),
    dragEnd: vi.fn(() => {
      draggable = null;
    }),
  };
  return {
    actions,
    state: {
      active: {
        get sensorId() {
          return sensorId;
        },
        get sensor() {
          return sensorId ? {} : null;
        },
        get draggable() {
          return draggable;
        },
      },
    },
    press: (event: MouseEvent, id: string | number) => activator?.(event, id),
    reset: () => {
      activator = undefined;
      sensorId = null;
      draggable = null;
    },
  };
});
vi.mock('@thisbeyond/solid-dnd', () => ({
  useDragDropContext: () => [mock.state, mock.actions],
}));

let dispose: (() => void) | undefined;
const onCancel = vi.fn();
function setup(
  distance = 10,
  options?: Parameters<typeof createDistancePointerSensor>[2]
) {
  let sensor!: ReturnType<typeof createDistancePointerSensor>;
  createRoot((cleanup) => {
    dispose = cleanup;
    sensor = createDistancePointerSensor(distance, onCancel, options);
  });
  const press = (x = 10, y = 20, button = 0) =>
    mock.press(
      new MouseEvent('mousedown', { clientX: x, clientY: y, button }),
      'item'
    );
  const move = (x: number, y: number, buttons = 1) => {
    const event = new MouseEvent('mousemove', {
      clientX: x,
      clientY: y,
      buttons,
      cancelable: true,
    });
    document.dispatchEvent(event);
    return event;
  };
  const up = (button = 0, x = 0, y = 0) => {
    const event = new MouseEvent('mouseup', {
      button,
      clientX: x,
      clientY: y,
      cancelable: true,
    });
    document.dispatchEvent(event);
    return event;
  };
  return { sensor, press, move, up };
}
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
  vi.restoreAllMocks();
  mock.reset();
  for (const action of Object.values(mock.actions)) action.mockClear();
  onCancel.mockClear();
});

describe('distance-only mouse sensor', () => {
  it('ignores other buttons, time, and movement up to the threshold', () => {
    vi.useFakeTimers();
    const { press, move, up } = setup();
    press(10, 20, 2);
    move(100, 100);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
    press();
    vi.advanceTimersByTime(5000);
    move(16, 28);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
    expect(up().defaultPrevented).toBe(false);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
  });

  it('allows a scoped manual activator without adding a global hold-to-drag handler', () => {
    vi.useFakeTimers();
    const { sensor, press, move, up } = setup(8, {
      id: 'section-pointer',
      manual: true,
    });
    expect(mock.actions.addSensor).toHaveBeenCalledWith({
      id: 'section-pointer',
      activators: {},
    });

    press();
    move(100, 100);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();

    sensor.start(
      new MouseEvent('mousedown', { clientX: 10, clientY: 20 }),
      'section'
    );
    vi.advanceTimersByTime(5000);
    move(18, 20);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
    move(19, 20);
    expect(mock.actions.sensorStart).toHaveBeenCalledWith('section-pointer', {
      x: 10,
      y: 20,
    });
    expect(mock.actions.dragStart).toHaveBeenCalledWith('section');
    up();
    expect(mock.actions.sensorEnd).toHaveBeenCalledOnce();
  });

  it('starts beyond the threshold with the press coordinates and clears selection', () => {
    const selection = vi.spyOn(window, 'getSelection');
    const removeAllRanges = vi.fn();
    selection.mockReturnValue({ removeAllRanges } as unknown as Selection);
    const { press, move, up } = setup();
    press();
    expect(move(16, 29).defaultPrevented).toBe(true);
    expect(mock.actions.sensorStart).toHaveBeenCalledWith(
      'distance-pointer-sensor',
      { x: 10, y: 20 }
    );
    expect(mock.actions.dragStart).toHaveBeenCalledWith('item');
    expect(mock.actions.sensorMove).toHaveBeenCalledWith({ x: 16, y: 29 });
    document.dispatchEvent(new Event('selectionchange'));
    expect(removeAllRanges).toHaveBeenCalledTimes(2);
    expect(up().defaultPrevented).toBe(true);
    expect(mock.actions.dragEnd).toHaveBeenCalledTimes(1);
    expect(mock.actions.sensorEnd).toHaveBeenCalledTimes(1);
    document.dispatchEvent(new Event('selectionchange'));
    expect(removeAllRanges).toHaveBeenCalledTimes(2);
  });

  it('drops on the target under the release, not the last move', () => {
    const { press, move, up } = setup();
    press();
    move(100, 100);
    // A scroll can move another target under the resting pointer.
    up(0, 100, 140);
    expect(mock.actions.sensorMove).toHaveBeenLastCalledWith({
      x: 100,
      y: 140,
    });
    const order = (fn: { mock: { invocationCallOrder: number[] } }) =>
      fn.mock.invocationCallOrder.at(-1) ?? 0;
    expect(order(mock.actions.sensorMove)).toBeLessThan(
      order(mock.actions.detectCollisions)
    );
    expect(order(mock.actions.detectCollisions)).toBeLessThan(
      order(mock.actions.dragEnd)
    );
  });

  it('cancels a pending press and does not activate on later movement', () => {
    const { sensor, press, move, up } = setup();
    press();
    expect(sensor.cancel()).toBe(true);
    expect(sensor.cancel()).toBe(false);
    move(100, 100);
    up();
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
    press();
    move(100, 100);
    expect(mock.actions.dragStart).toHaveBeenCalledTimes(1);
  });

  it('does not restart a cancelled drag until mouseup, then permits a new press', () => {
    const { sensor, press, move, up } = setup();
    press();
    move(100, 100);
    expect(sensor.cancel()).toBe(true);
    move(120, 120);
    expect(mock.actions.dragStart).toHaveBeenCalledTimes(1);
    expect(mock.actions.sensorMove).toHaveBeenCalledTimes(1);
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(mock.actions.dragEnd).toHaveBeenCalledTimes(1);
    up();
    expect(mock.actions.sensorEnd).toHaveBeenCalledTimes(1);
    press();
    move(100, 100);
    expect(mock.actions.dragStart).toHaveBeenCalledTimes(2);
  });

  it('keeps a drag through other buttons and cancels it once no button is held', () => {
    const { press, move, up } = setup();
    press();
    move(100, 100);
    up(2);
    expect(mock.actions.dragEnd).not.toHaveBeenCalled();
    expect(mock.actions.sensorEnd).not.toHaveBeenCalled();
    // The primary release happened outside the document, so no mouseup came.
    move(120, 120, 0);
    expect(onCancel).toHaveBeenCalledOnce();
    expect(mock.actions.dragEnd).toHaveBeenCalledOnce();
    expect(mock.actions.sensorEnd).toHaveBeenCalledOnce();
    up();
    expect(mock.actions.dragEnd).toHaveBeenCalledOnce();
    press();
    move(100, 100);
    expect(mock.actions.dragStart).toHaveBeenCalledTimes(2);
  });

  it('releases the sensor on blur and cancels active work on cleanup', () => {
    const { sensor, press, move } = setup();
    press();
    move(100, 100);
    expect(sensor.cancel(true)).toBe(true);
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(mock.actions.sensorEnd).toHaveBeenCalledTimes(1);
    press();
    move(100, 100);
    dispose?.();
    dispose = undefined;
    expect(onCancel).toHaveBeenCalledTimes(2);
    expect(mock.actions.removeSensor).toHaveBeenCalledWith(
      'distance-pointer-sensor'
    );
    document.dispatchEvent(new MouseEvent('mouseup'));
    expect(mock.actions.sensorEnd).toHaveBeenCalledTimes(2);
  });

  it('releases a pending press on blur and cleans its listeners on disposal', () => {
    const { sensor, press, move } = setup();
    press();
    expect(sensor.cancel(true)).toBe(true);
    move(100, 100);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
    press();
    dispose?.();
    dispose = undefined;
    move(100, 100);
    expect(mock.actions.dragStart).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
    expect(mock.actions.removeSensor).toHaveBeenCalledTimes(1);
  });

  it('does not cancel twice when disposal follows Escape', () => {
    const { sensor, press, move } = setup();
    press();
    move(100, 100);
    sensor.cancel();
    dispose?.();
    dispose = undefined;
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(mock.actions.dragEnd).toHaveBeenCalledTimes(1);
    expect(mock.actions.sensorEnd).toHaveBeenCalledTimes(1);
  });
});

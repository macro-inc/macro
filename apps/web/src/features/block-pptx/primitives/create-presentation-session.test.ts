import type { DeckOutline, EditResult } from '@core/pptx-engine/types';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type {
  EditOutcome,
  HistoryState,
  PresentationEngine,
} from '../context/pptx-editor-context';
import { createPresentationSession } from './create-presentation-session';

function deck(title: string, ids = [256, 257]): DeckOutline {
  return {
    width: 960,
    height: 540,
    masters: [],
    layouts: [],
    themeColors: [],
    tableStyles: [],
    slides: ids.map((id, index) => ({
      id,
      index,
      layout: 'Title Only',
      background: { kind: 'none', own: false },
      hidden: false,
      title,
      shapes: [],
    })),
  };
}

const changed: EditResult = {
  created: [],
  changedSlides: [256],
  structureChanged: false,
  replaced: 0,
};

function fakeEngine() {
  const title = 'Original';
  const history: HistoryState = { canUndo: false, canRedo: false };
  const listeners = new Set<
    (result: EditResult, history: HistoryState) => void
  >();
  const outcome = (result: EditResult | null): EditOutcome => ({
    result,
    history,
  });
  const engine: PresentationEngine = {
    outline: async () => deck(title),
    slideOutline: async (index) => deck(title).slides[index],
    render: async () => {
      throw new Error('not rendered in tests');
    },
    renderLayer: async () => {
      throw new Error('not rendered in tests');
    },
    textLayout: async () => null,
    apply: async () => {
      history.canUndo = true;
      return outcome(changed);
    },
    breakGroup: async () => outcome(null),
    undo: async () => outcome(null),
    redo: async () => outcome(null),
    save: async () => new TextEncoder().encode(title),
    close: () => {},
    copyShapes: async () => '{}',
    copySlides: async () => '{}',
    findText: async () => [],
    collaborative: true,
    onRemoteChange: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
  return {
    engine,
    emitRemote: (result: EditResult, nextHistory: HistoryState) => {
      for (const listener of listeners) listener(result, nextHistory);
    },
  };
}

function setup() {
  const { engine, emitRemote } = fakeEngine();
  const errors: string[] = [];
  return createRoot((dispose) => {
    const session = createPresentationSession({
      engine,
      canEdit: () => true,
      notifyError: (m) => errors.push(m),
    });
    return {
      session,
      engine,
      errors,
      emitRemote,
      dispose,
    };
  });
}

describe('presentation session edits', () => {
  it('asks for new pixels before the changed slide outline is read back', async () => {
    const t = setup();
    await t.session.refresh();
    const before = t.session.slideVersion(256);
    let releaseOutline: () => void = () => {};
    const outlineRead = new Promise<void>((resolve) => {
      releaseOutline = resolve;
    });
    const read = t.engine.slideOutline;
    t.engine.slideOutline = async (index) => {
      await outlineRead;
      return read(index);
    };

    const applied = t.session.apply([
      { op: 'setText', slide: 256, shape: 2, text: 'Now' },
    ]);
    await vi.waitFor(() =>
      expect(t.session.slideVersion(256)).toBeGreaterThan(before)
    );

    releaseOutline();
    await applied;
    expect(t.session.slideVersion(256)).toBe(before + 1);
    t.dispose();
  });

  it('undoes only after typing still on its way has been applied', async () => {
    const t = setup();
    await t.session.refresh();
    const order: string[] = [];
    const engineUndo = t.engine.undo;
    t.engine.undo = async () => {
      order.push('undo');
      return engineUndo();
    };
    let applyTyping: () => void = () => {};
    const typing = new Promise<void>((resolve) => {
      applyTyping = () => {
        order.push('typing');
        resolve();
      };
    });
    t.session.registerPending(() => typing);

    const undone = t.session.undo();
    applyTyping();
    await undone;
    expect(order).toEqual(['typing', 'undo']);
    t.dispose();
  });

  it('bumps render versions and updates history when remote changes arrive', async () => {
    const t = setup();
    await t.session.refresh();
    const before = t.session.slideVersion(256);

    t.emitRemote(changed, { canUndo: true, canRedo: false });
    await vi.waitFor(() =>
      expect(t.session.slideVersion(256)).toBe(before + 1)
    );
    expect(t.session.history()).toEqual({ canUndo: true, canRedo: false });
    t.dispose();
  });
});

import type { DeckOutline, EditResult } from '@core/pptx-engine/types';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type {
  EditOutcome,
  PresentationEngine,
  PresentationSaveOutcome,
  StoredPresentation,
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

/** An engine whose open document is a title, swapped by `reopen`. */
function fakeEngine() {
  let title = 'Original';
  const history = { canUndo: false, canRedo: false };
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
    reopen: vi.fn(async (latest: StoredPresentation) => {
      title = new TextDecoder().decode(latest.bytes);
    }),
    close: () => {},
    copyShapes: async () => '{}',
    copySlides: async () => '{}',
    findText: async () => [],
  };
  return engine;
}

type Persist = (
  bytes: Uint8Array,
  expectedVersion: number
) => Promise<PresentationSaveOutcome>;

function setup(
  options: { persist?: Persist; engine?: PresentationEngine } = {}
) {
  const engine = options.engine ?? fakeEngine();
  const watchers = new Set<() => void>();
  const notices: string[] = [];
  const errors: string[] = [];
  const replaced = vi.fn();
  let latest = 'Edited elsewhere';
  return createRoot((dispose) => {
    const session = createPresentationSession({
      engine,
      persist: options.persist ?? (async () => ({ saved: 2 })),
      storedVersion: 1,
      canEdit: () => true,
      notifyError: (m) => errors.push(m),
      notifyInfo: (m) => notices.push(m),
      notifyWarning: (m) => notices.push(m),
      watchStoredFile: (onChange) => {
        watchers.add(onChange);
        return () => watchers.delete(onChange);
      },
      fetchLatest: async () => ({
        bytes: new TextEncoder().encode(latest).buffer as ArrayBuffer,
        version: 2,
      }),
      autosaveDelay: 0,
    });
    session.onReplaced(replaced);
    return {
      session,
      engine,
      notices,
      errors,
      replaced,
      dispose,
      setLatest: (value: string) => {
        latest = value;
      },
      announce: () => {
        for (const watcher of watchers) watcher();
      },
      watcherCount: () => watchers.size,
    };
  });
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe('presentation session reload', () => {
  it('loads the stored version when nothing is unsaved', async () => {
    const t = setup();
    await t.session.refresh();
    const before = t.session.slideVersion(256);

    expect(await t.session.reload()).toBe(true);

    expect(t.engine.reopen).toHaveBeenCalledTimes(1);
    expect(t.session.outline()?.slides[0].title).toBe('Edited elsewhere');
    expect(t.session.slideVersion(256)).toBeGreaterThan(before);
    expect(t.session.history()).toEqual({ canUndo: false, canRedo: false });
    expect(t.replaced).toHaveBeenCalledTimes(1);
    t.dispose();
  });

  it('keeps unsaved edits instead of reloading', async () => {
    const t = setup();
    await t.session.refresh();
    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 2 }]);
    expect(t.session.saveState()).toBe('dirty');

    expect(await t.session.reload()).toBe(false);
    expect(t.engine.reopen).not.toHaveBeenCalled();
    expect(t.session.outline()?.slides[0].title).toBe('Original');
    t.dispose();
  });

  it('reloads on announcements and says so', async () => {
    const t = setup();
    await t.session.refresh();
    t.announce();
    await settle();
    await settle();
    expect(t.session.outline()?.slides[0].title).toBe('Edited elsewhere');
    expect(t.notices).toEqual(['Updated with changes made elsewhere.']);

    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 2 }]);
    t.setLatest('Edited again');
    t.announce();
    await settle();
    expect(t.session.outline()?.slides[0].title).toBe('Edited elsewhere');
    expect(t.notices.at(-1)).toMatch(/changed elsewhere/);
    expect(t.errors).toEqual([]);
    t.dispose();
  });

  it('stops watching when disposed', async () => {
    const t = setup();
    expect(t.watcherCount()).toBe(1);
    t.dispose();
    expect(t.watcherCount()).toBe(0);
  });
});

/**
 * A shared presentation: `reopen` brings a stored version's changes in and
 * records that it holds that version, as the collaborative engine does.
 */
function sharedEngine() {
  const engine = fakeEngine();
  let held = 1;
  const reopen = vi.fn(async (latest: StoredPresentation) => {
    held = Math.max(held, latest.version);
  });
  const onSaved = vi.fn((version: number) => {
    held = Math.max(held, version);
  });
  return {
    ...engine,
    collaborative: true,
    reopen,
    onSaved,
    storedVersion: () => held,
  } satisfies PresentationEngine;
}

describe('presentation session saving', () => {
  it('bases each save on the version the last one stored', async () => {
    const persist = vi.fn<Persist>(async (_bytes, expected) => ({
      saved: expected + 1,
    }));
    const t = setup({ persist });
    await t.session.refresh();
    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 2 }]);
    await t.session.save();
    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 3 }]);
    await t.session.save();

    expect(persist.mock.calls.map(([, expected]) => expected)).toEqual([1, 2]);
    expect(t.session.saveState()).toBe('saved');
    t.dispose();
  });

  it('never overwrites a version stored since; it keeps its edits unsaved', async () => {
    const persist = vi.fn<Persist>(async () => ({ conflict: 2 }));
    const t = setup({ persist });
    await t.session.refresh();
    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 2 }]);

    await expect(t.session.save()).rejects.toThrow(/changed elsewhere/);

    expect(persist).toHaveBeenCalledTimes(1);
    expect(t.session.saveState()).toBe('error');
    expect(t.errors).toEqual([expect.stringMatching(/changed elsewhere/)]);
    t.dispose();
  });

  it('brings a version stored since into a shared presentation, then saves on top of it', async () => {
    const engine = sharedEngine();
    const persist = vi.fn<Persist>(async (_bytes, expected) =>
      expected === 1 ? { conflict: 2 } : { saved: 3 }
    );
    const t = setup({ persist, engine });
    await t.session.refresh();
    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 2 }]);

    await t.session.save();

    expect(persist.mock.calls.map(([, expected]) => expected)).toEqual([1, 2]);
    expect(engine.reopen).toHaveBeenCalledTimes(1);
    expect(engine.reopen.mock.calls[0][0].version).toBe(2);
    expect(engine.onSaved).toHaveBeenCalledWith(3);
    expect(t.session.saveState()).toBe('saved');
    expect(t.errors).toEqual([]);
    t.dispose();
  });

  it('gives up on a shared presentation that keeps changing, saving nothing', async () => {
    const engine = sharedEngine();
    let latest = 1;
    const persist = vi.fn<Persist>(async () => ({ conflict: ++latest }));
    const t = setup({ persist, engine });
    await t.session.refresh();
    await t.session.apply([{ op: 'deleteShape', slide: 256, shape: 2 }]);

    await expect(t.session.save()).rejects.toThrow(/keeps changing/);

    expect(persist).toHaveBeenCalledTimes(3);
    expect(t.session.saveState()).toBe('error');
    t.dispose();
  });
});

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
});

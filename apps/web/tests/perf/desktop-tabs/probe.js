// Injected into the app page before any of its scripts (Playwright
// addInitScript). It counts what the page does without touching the app:
// long tasks, animation frames and frame gaps, and the time from a tab
// switch's keydown to the first frame painted with the target tab's content
// visible. Plain JavaScript, so it runs as is in the page.
(() => {
  const FRAME_MS = 1000 / 60;
  const probe = {
    longTasks: { count: 0, totalMs: 0 },
    frames: { count: 0, dropped: 0, longestGapMs: 0 },
    lastKeydownAt: undefined,
  };

  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        probe.longTasks.count += 1;
        probe.longTasks.totalMs += entry.duration;
      }
    }).observe({ type: 'longtask', buffered: true });
  } catch {
    // No long task timing in this browser: counts stay zero.
  }

  // A frame gap of more than one and a half frames lost at least one frame.
  let previous;
  const onFrame = (now) => {
    if (previous !== undefined) {
      const gap = now - previous;
      probe.frames.count += 1;
      if (gap > FRAME_MS * 1.5) {
        probe.frames.dropped += Math.round(gap / FRAME_MS) - 1;
      }
      if (gap > probe.frames.longestGapMs) probe.frames.longestGapMs = gap;
    }
    previous = now;
    requestAnimationFrame(onFrame);
  };
  // Off in the diagnosis control that measures the loop's own cost.
  if (window.__desktopTabsBenchNoFrames !== true) {
    requestAnimationFrame(onFrame);
  }

  // The keydown that starts a switch, timed by the event's own timestamp
  // (when the browser received the input), before any app handler runs.
  window.addEventListener(
    'keydown',
    (event) => {
      probe.lastKeydownAt = event.timeStamp;
    },
    { capture: true }
  );

  probe.reset = () => {
    probe.longTasks = { count: 0, totalMs: 0 };
    probe.frames = { count: 0, dropped: 0, longestGapMs: 0 };
    previous = undefined;
  };

  probe.snapshot = () => ({
    longTasks: { ...probe.longTasks },
    frames: { ...probe.frames },
    domNodes: document.getElementsByTagName('*').length,
    heap: performance.memory
      ? {
          usedBytes: performance.memory.usedJSHeapSize,
          totalBytes: performance.memory.totalJSHeapSize,
        }
      : undefined,
  });

  // Whether an element is on screen: rendered (not under
  // `content-visibility: hidden`, `visibility: hidden` or `display: none`),
  // with a size, in the viewport, and not inert.
  const shown = (element) => {
    if (!element.isConnected || element.closest('[inert]')) return false;
    const visible = element.checkVisibility({
      contentVisibilityAuto: true,
      visibilityProperty: true,
      opacityProperty: true,
    });
    if (!visible) return false;
    const box = element.getBoundingClientRect();
    if (box.width === 0 || box.height === 0) return false;
    return box.bottom > 0 && box.top < window.innerHeight;
  };

  // Elements whose text held each marker when last searched. Checking them
  // first is cheap; the full search (native XPath over every text node) runs
  // when none is left in the document, and otherwise every third check, so
  // freshly rendered copies are found without walking a large DOM each frame.
  const known = new Map();
  let checks = 0;
  const markerVisible = (marker) => {
    checks += 1;
    const cached = (known.get(marker) ?? []).filter(
      (element) => element.isConnected
    );
    if (cached.some(shown)) return true;
    if (cached.length > 0 && checks % 3 !== 0) return false;

    const found = document.evaluate(
      `//text()[contains(., "${marker}")]`,
      document.body,
      null,
      XPathResult.ORDERED_NODE_SNAPSHOT_TYPE,
      null
    );
    const elements = [];
    for (let index = 0; index < found.snapshotLength; index += 1) {
      const element = found.snapshotItem(index).parentElement;
      if (element) elements.push(element);
    }
    known.set(marker, elements);
    return elements.some(shown);
  };
  probe.markerVisible = markerVisible;

  // Resolves with the milliseconds from the last keydown to the first frame
  // after `marker` became visible: checked each animation frame, then the
  // frame is let paint (a task queued from rAF runs after the paint).
  probe.waitForSwitch = (marker, timeoutMs) =>
    new Promise((resolve, reject) => {
      const startedAt = performance.now();
      const check = () => {
        if (markerVisible(marker)) {
          requestAnimationFrame(() => {
            const channel = new MessageChannel();
            channel.port1.onmessage = () => {
              const end = performance.now();
              resolve({
                keydownToPaintMs:
                  probe.lastKeydownAt === undefined
                    ? undefined
                    : end - probe.lastKeydownAt,
                waitedMs: end - startedAt,
              });
            };
            channel.port2.postMessage(undefined);
          });
          return;
        }
        if (performance.now() - startedAt > timeoutMs) {
          reject(
            new Error(`switch to "${marker}" not painted in ${timeoutMs}ms`)
          );
          return;
        }
        requestAnimationFrame(check);
      };
      check();
    });

  // Arms the wait before the key is sent, so the measurement doesn't miss a
  // switch that paints within the driver's round trip.
  probe.armSwitch = (marker, timeoutMs) => {
    probe.pendingSwitch = probe.waitForSwitch(marker, timeoutMs);
  };

  window.__desktopTabsBench = probe;
})();

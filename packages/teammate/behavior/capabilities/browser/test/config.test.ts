import { expect, test } from 'bun:test';
import { browserConfig } from '../config.ts';

test("the browser answers where startup says, screenshots go to its private state, downloads, long snapshots and screen frames to its run state, and the driver files are the harness’s and its own, the busy marker is where the image watches, and the network is the image's snapshot", () => {
  expect(
    browserConfig({
      browserEndpoint: 'http://127.0.0.1:9333',
      browserBusy: '/run/macro-agent/browser-busy',
      browserNetwork: '/run/macro-agent-browser-applied.json',
      state: {
        private: (owner) => `/state/private/${owner}`,
        run: (owner) => `/state/run/${owner}`,
      },
      config: { home: '/home/macro/agent' },
      join: (...parts) => parts.join('/'),
    })
  ).toEqual({
    endpoint: 'http://127.0.0.1:9333',
    screenshots: '/state/private/browser/screenshots',
    downloads: '/state/run/browser/downloads',
    snapshots: '/state/run/browser/snapshots',
    frames: '/state/run/browser/frames',
    screenGrabber: 'ffmpeg-x11grab',
    screenDriver: '/home/macro/agent/state/screen-driver',
    solverLease: '/state/run/browser/solver-lease.json',
    busy: '/run/macro-agent/browser-busy',
    network: '/run/macro-agent-browser-applied.json',
  });
});

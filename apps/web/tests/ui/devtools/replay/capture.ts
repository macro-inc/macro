import type { CaptureFile } from '../../../../src/features/devtools/capture/capture-file';

/** When the recording starts. Every time in the capture counts from here. */
const START = Date.parse('2026-12-09T02:00:00.000Z');
const BODY = 5;

/**
 * A saved capture: a 10 second recording of a page that says "recorded page"
 * and gets a second paragraph after 3 seconds, with 3 events of 2 sources.
 */
export const CAPTURE = {
  version: 1,
  createdAt: '2026-12-09T02:00:10.000Z',
  app: { build: 'dev', mode: 'test', platform: 'web', url: '' },
  sources: [
    {
      id: 'logs',
      title: 'Logs',
      snapshot: null,
      events: [
        {
          seq: 1,
          at: START + 1000,
          source: 'logs',
          level: 'info',
          name: 'console',
          data: { args: ['saved-log-line'] },
        },
        {
          seq: 3,
          at: START + 7000,
          source: 'logs',
          level: 'error',
          name: 'uncaught',
          data: { message: 'saved-error' },
        },
      ],
    },
    {
      id: 'cache',
      title: 'Cache',
      snapshot: { entries: 2 },
      events: [
        {
          seq: 2,
          at: START + 4000,
          source: 'cache',
          level: 'debug',
          name: 'call',
          data: { method: 'read', ms: 3 },
        },
      ],
    },
  ],
  // rrweb's own shapes: a Meta event, a full snapshot, then two changes.
  rrweb: [
    {
      type: 4,
      timestamp: START,
      data: { href: 'http://localhost/', width: 800, height: 600 },
    },
    {
      type: 2,
      timestamp: START,
      data: {
        initialOffset: { left: 0, top: 0 },
        node: {
          type: 0,
          id: 1,
          childNodes: [
            { type: 1, id: 2, name: 'html', publicId: '', systemId: '' },
            {
              type: 2,
              id: 3,
              tagName: 'html',
              attributes: {},
              childNodes: [
                {
                  type: 2,
                  id: 4,
                  tagName: 'head',
                  attributes: {},
                  childNodes: [],
                },
                {
                  type: 2,
                  id: BODY,
                  tagName: 'body',
                  attributes: {},
                  childNodes: [
                    {
                      type: 2,
                      id: 6,
                      tagName: 'p',
                      attributes: {},
                      childNodes: [
                        { type: 3, id: 7, textContent: 'recorded page' },
                      ],
                    },
                  ],
                },
              ],
            },
          ],
        },
      },
    },
    {
      type: 3,
      timestamp: START + 3000,
      data: {
        source: 0,
        texts: [],
        attributes: [],
        removes: [],
        adds: [
          {
            parentId: BODY,
            nextId: null,
            node: {
              type: 2,
              id: 8,
              tagName: 'p',
              attributes: {},
              childNodes: [],
            },
          },
          {
            parentId: 8,
            nextId: null,
            node: { type: 3, id: 9, textContent: 'added after 3 seconds' },
          },
        ],
      },
    },
    {
      type: 3,
      timestamp: START + 10_000,
      data: { source: 3, id: BODY, x: 0, y: 0 },
    },
  ],
} satisfies CaptureFile;

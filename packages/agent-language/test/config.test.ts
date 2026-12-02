/** The config checks (RULES.md T9) and that the analyzer follows its config. */

import { describe, expect, test } from 'bun:test';
import { analyze, methodNames } from '../src/analyze';
import { ConfigError, parseConfig } from '../src/config';

const BASE = {
  root: 'sdk',
  namespaces: {
    crm: {
      namespaces: {
        contacts: {
          methods: {
            byId: { returns: { handle: 'Contact' }, sync: true },
            list: { returns: { handles: 'Contact' } },
          },
        },
      },
    },
  },
  handles: {
    Entity: { props: ['id'], methods: { archive: { returns: 'data' } } },
    Contact: { extends: 'Entity', methods: { email: { returns: 'data' } } },
  },
};

function withHandles(handles: Record<string, unknown>): unknown {
  return { ...BASE, handles: { ...BASE.handles, ...handles } };
}

describe('config checks', () => {
  test('the base config is valid', () => {
    expect(() => parseConfig(BASE)).not.toThrow();
  });

  const bad: [string, unknown][] = [
    [
      'a banned method name',
      // biome-ignore lint/suspicious/noThenProperty: a config naming a `then` method is the case under test
      withHandles({ X: { methods: { then: { returns: 'data' } } } }),
    ],
    ['a banned prop name', withHandles({ X: { props: ['constructor'] } })],
    [
      'a banned namespace name',
      { ...BASE, namespaces: { __proto__x: {}, toString: {} } },
    ],
    [
      'an unknown returned type',
      withHandles({ X: { methods: { y: { returns: { handle: 'Nope' } } } } }),
    ],
    ['an unknown extends', withHandles({ X: { extends: 'Nope' } })],
    [
      'an extends cycle',
      withHandles({ A: { extends: 'B' }, B: { extends: 'A' } }),
    ],
    [
      'a prop that is also a method',
      withHandles({ X: { props: ['y'], methods: { y: { returns: 'data' } } } }),
    ],
    [
      'a bad returns',
      withHandles({ X: { methods: { y: { returns: 'handle' } } } }),
    ],
    ['an unknown key', { ...BASE, extra: 1 }],
    [
      'a method that overrides an ancestor method',
      withHandles({
        Contact: {
          extends: 'Entity',
          methods: { archive: { returns: 'data' } },
        },
      }),
    ],
    [
      'a prop that overrides an ancestor prop',
      withHandles({ Contact: { extends: 'Entity', props: ['id'] } }),
    ],
    ['a builtin root', { ...BASE, root: 'Object' }],
    [
      'extends naming a prototype member',
      withHandles({ X: { extends: 'hasOwnProperty' } }),
    ],
    ['a root that is not an identifier', { ...BASE, root: 'a.b' }],
  ];
  for (const [name, config] of bad)
    test(`refuses ${name}`, () => {
      expect(() => parseConfig(config)).toThrow(ConfigError);
    });
});

describe('the analyzer follows the config', () => {
  const config = parseConfig(BASE);

  test('a nested namespace under another root', () => {
    const result = analyze(
      'await Promise.all((await sdk.crm.contacts.list()).map((c) => c.archive()));\n' +
        'return await sdk.crm.contacts.byId("c1").email();',
      config
    );
    expect(methodNames(result)).toEqual([
      'Contact.email',
      'Entity.archive',
      'crm.contacts.byId',
      'crm.contacts.list',
    ]);
    if (result.ok)
      expect(
        result.calls.find((c) => c.method === 'Entity.archive')?.receivers
      ).toEqual(['Contact']);
  });

  test('an inherited prop reads as data', () => {
    expect(analyze('return sdk.crm.contacts.byId("c1").id;', config).ok).toBe(
      true
    );
  });

  for (const [source, rule] of [
    ['await macro.tasks.create({});', 'S1'],
    ['await sdk.crm.deals.list();', 'T1'],
    ['await sdk.crm.contacts.hasOwnProperty("x");', 'T1'],
    ['await sdk.crm.contacts.byId("c1").hasOwnProperty("x");', 'T2'],
    ['await sdk.crm.contacts.byId("c1").email;', 'T2'],
    ['await sdk.crm.contacts.list().length;', 'T4'],
  ] as const)
    test(`${source} -> ${rule}`, () => {
      const result = analyze(source, config);
      expect(result.ok).toBe(false);
      if (!result.ok) expect(result.errors[0]?.rule).toBe(rule);
    });
});

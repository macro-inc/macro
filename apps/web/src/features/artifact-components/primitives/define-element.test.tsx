import { createMemo, For, Show } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { elementSpec } from '../core/element-spec';
import { defineElement } from './define-element';

const SPEC = elementSpec({
  tag: 'macro-test-probe',
  component: 'Probe',
  summary: 'A test element.',
  properties: {
    label: { kind: 'string', description: 'Label.' },
    tone: {
      kind: 'string',
      values: ['calm', 'loud'],
      description: 'Tone.',
    },
    open: { kind: 'boolean', reflect: true, description: 'Open.' },
    count: { kind: 'number', description: 'Count.' },
    items: { kind: 'json', propertyOnly: true, description: 'Items.' },
  },
  slots: { '': 'Body.', footer: 'Footer.' },
  events: { toggle: 'Toggled.' },
  methods: { show: 'Opens it.' },
  example: '<macro-test-probe></macro-test-probe>',
});

type Probe = HTMLElement & {
  label: string | undefined;
  tone: string | undefined;
  open: boolean;
  count: number | undefined;
  items: unknown;
  show(): void;
};

defineElement(SPEC, (context) => {
  context.method('show', () => {
    context.set('open', true);
    context.emit('toggle', { open: true });
  });
  const items = createMemo(() =>
    Array.isArray(context.props.items) ? context.props.items : []
  );
  return (
    <section data-part="root">
      <h2 data-part="label">{context.props.label}</h2>
      <span data-part="tone">{context.props.tone ?? 'none'}</span>
      <span data-part="count">{String(context.props.count)}</span>
      <ul>
        <For each={items()}>{(item) => <li>{String(item)}</li>}</For>
      </ul>
      <Show when={context.props.open}>
        <div data-part="body">{context.place()}</div>
      </Show>
      <footer data-part="footer">{context.place('footer')}</footer>
    </section>
  );
});

function part(element: Element, name: string) {
  return element.querySelector(`[data-part="${name}"]`);
}

function create(html: string): Probe {
  document.body.innerHTML = html;
  const element = document.body.querySelector('macro-test-probe');
  if (!(element instanceof HTMLElement)) throw new Error('not rendered');
  return element as Probe;
}

const microtask = () => new Promise<void>((resolve) => queueMicrotask(resolve));

afterEach(() => {
  document.body.innerHTML = '';
});

describe('defineElement', () => {
  it('reads attributes as typed properties and follows changes', () => {
    const element = create(
      '<macro-test-probe label="Hi" tone="loud" count="3"></macro-test-probe>'
    );
    expect(part(element, 'label')?.textContent).toBe('Hi');
    expect(element.tone).toBe('loud');
    expect(element.count).toBe(3);
    element.setAttribute('label', 'Bye');
    expect(part(element, 'label')?.textContent).toBe('Bye');
  });

  it('reads a value outside an enumerated set as unset', () => {
    const element = create(
      '<macro-test-probe tone="shrill"></macro-test-probe>'
    );
    expect(element.tone).toBeUndefined();
    expect(part(element, 'tone')?.textContent).toBe('none');
  });

  it('marks itself and the page nodes it holds', () => {
    const element = create(
      '<macro-test-probe><p id="note">Body</p><b slot="footer">Foot</b></macro-test-probe>'
    );
    expect(element.hasAttribute('data-macro-ui')).toBe(true);
    expect(
      document.getElementById('note')?.hasAttribute('data-macro-slot')
    ).toBe(true);
    expect(part(element, 'footer')?.textContent).toBe('Foot');
  });

  it('keeps unrendered slot nodes in the document, and renders them when shown', () => {
    const element = create(
      '<macro-test-probe><p id="note">Body</p></macro-test-probe>'
    );
    expect(document.getElementById('note')).not.toBeNull();
    expect(part(element, 'body')).toBeNull();
    element.show();
    expect(
      part(element, 'body')?.contains(document.getElementById('note'))
    ).toBe(true);
  });

  it('reflects what it changes itself, and emits its events', () => {
    const element = create('<macro-test-probe></macro-test-probe>');
    const toggles: unknown[] = [];
    element.addEventListener('toggle', (event) => {
      if (event instanceof CustomEvent) toggles.push(event.detail);
    });
    element.show();
    expect(element.hasAttribute('open')).toBe(true);
    expect(toggles).toEqual([{ open: true }]);
  });

  it('does not reflect a property the page sets unless the spec says so', () => {
    const element = create('<macro-test-probe></macro-test-probe>');
    element.label = 'Set';
    expect(element.hasAttribute('label')).toBe(false);
    expect(part(element, 'label')?.textContent).toBe('Set');
  });

  it('takes children the page adds after it renders', () => {
    const element = create('<macro-test-probe open></macro-test-probe>');
    const late = document.createElement('p');
    late.textContent = 'Late';
    element.append(late);
    return Promise.resolve().then(() => {
      expect(part(element, 'body')?.textContent).toBe('Late');
    });
  });

  it('sets property-only values from script', () => {
    const element = create('<macro-test-probe></macro-test-probe>');
    element.items = ['a', 'b'];
    expect(element.querySelectorAll('li')).toHaveLength(2);
  });

  it('hands its nodes back when removed and renders again when returned', async () => {
    const element = create(
      '<macro-test-probe open><p id="note">Body</p></macro-test-probe>'
    );
    element.remove();
    await microtask();
    expect(element.querySelector('[data-part]')).toBeNull();
    expect(
      element.querySelector('#note')?.hasAttribute('data-macro-slot')
    ).toBe(false);
    document.body.append(element);
    expect(part(element, 'body')?.querySelectorAll('#note')).toHaveLength(1);
  });

  it('does not bring back a node the page removed', async () => {
    const element = create(
      '<macro-test-probe open><p id="gone">Gone</p></macro-test-probe>'
    );
    document.getElementById('gone')?.remove();
    element.remove();
    await microtask();
    document.body.append(element);
    expect(document.getElementById('gone')).toBeNull();
  });

  it('survives a move within the document', async () => {
    const element = create(
      '<macro-test-probe label="Kept"></macro-test-probe>'
    );
    const holder = document.createElement('div');
    document.body.append(holder);
    holder.append(element);
    await microtask();
    expect(part(element, 'label')?.textContent).toBe('Kept');
    expect(element.querySelectorAll('[data-part="root"]')).toHaveLength(1);
  });
});

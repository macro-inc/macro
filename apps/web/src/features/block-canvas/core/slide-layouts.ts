/**
 * The layouts a new slide can start from. Each is plain slide markup: the
 * deck's own style sets its type, and the layout only arranges the boxes, so a
 * slide added to an imported deck looks like the rest of it.
 */
export const SLIDE_LAYOUTS = [
  'title',
  'title-content',
  'section',
  'two-columns',
  'quote',
  'big-number',
  'blank',
] as const;
export type SlideLayout = (typeof SLIDE_LAYOUTS)[number];

export const SLIDE_LAYOUT_LABELS: Record<SlideLayout, string> = {
  title: 'Title',
  'title-content': 'Title and text',
  section: 'Section',
  'two-columns': 'Two columns',
  quote: 'Quote',
  'big-number': 'Big number',
  blank: 'Blank',
};

const PADDED = 'padding: 120px 160px; display: flex; flex-direction: column';

const BODIES: Record<SlideLayout, { style: string; body: string }> = {
  title: {
    style: `${PADDED}; justify-content: center; gap: 40px`,
    body: `
  <h1>Title</h1>
  <p>Double-click any text to edit it.</p>`,
  },
  'title-content': {
    style: `${PADDED}; gap: 56px`,
    body: `
  <h2>Heading</h2>
  <ul style="margin: 0; padding-left: 1.2em; display: flex; flex-direction: column; gap: 24px">
    <li>First point</li>
    <li>Second point</li>
    <li>Third point</li>
  </ul>`,
  },
  section: {
    style: `${PADDED}; justify-content: flex-end; gap: 24px`,
    body: `
  <p style="opacity: 0.6">01</p>
  <h1>Section</h1>`,
  },
  'two-columns': {
    style: `${PADDED}; gap: 64px`,
    body: `
  <h2>Heading</h2>
  <div style="display: flex; gap: 96px">
    <div style="flex: 1; display: flex; flex-direction: column; gap: 20px">
      <h3>First</h3>
      <p>What the first column says.</p>
    </div>
    <div style="flex: 1; display: flex; flex-direction: column; gap: 20px">
      <h3>Second</h3>
      <p>What the second column says.</p>
    </div>
  </div>`,
  },
  quote: {
    style: `${PADDED}; justify-content: center; gap: 48px`,
    body: `
  <h2 style="font-weight: 500">“A line worth remembering.”</h2>
  <p style="opacity: 0.6">Name, role</p>`,
  },
  'big-number': {
    style: `${PADDED}; justify-content: center; gap: 24px`,
    body: `
  <h1 style="font-size: 240px; line-height: 1">42%</h1>
  <p>What the number means.</p>`,
  },
  blank: { style: '', body: '' },
};

/** A new slide's markup in a layout, under its own id. */
export function slideLayoutHtml(layout: SlideLayout, id: string): string {
  const { style, body } = BODIES[layout];
  const styled = style ? ` style="${style}"` : '';
  return `<section id="${id}"${styled}>${body}${body ? '\n' : ''}</section>`;
}

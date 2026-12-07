import { elementSpec } from '../element-spec';

export const STEPPER_SPEC = elementSpec({
  tag: 'macro-stepper',
  component: 'Stepper',
  summary:
    'Shows one step of a multi-step flow at a time (a wizard or onboarding), animating between steps. Each child element is a step; the page moves between them by setting `step` (e.g. from Back and Next buttons). It draws no buttons or progress of its own.',
  properties: {
    step: {
      kind: 'number',
      description:
        'Index of the step shown, from 0. Default 0. An index with no step shows nothing.',
    },
    transition: {
      kind: 'string',
      values: ['fade', 'slide', 'slide-full', 'scale'],
      description:
        'How steps change: `fade` (default), `slide` (a short slide in the direction of travel), `slide-full` (the whole width), or `scale`. Reduced motion switches instantly.',
    },
  },
  slots: {
    '': 'The steps, in order: one child element each. Steps not shown stay in the page, hidden and inert, so their fields keep their values and ids still resolve.',
  },
  example:
    '<macro-stepper id="setup" step="0" transition="slide">\n  <div><h3>Welcome</h3></div>\n  <div><h3>Profile</h3></div>\n</macro-stepper>\n<!-- script: setup.step = setup.step + 1 -->',
});

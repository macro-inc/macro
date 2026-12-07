import { Stepper } from '@ui/components/Stepper';
import { createMemo, For } from 'solid-js';
import { match } from 'ts-pattern';
import { STEPPER_SPEC } from '../core/specs/stepper';
import { defineElement } from '../primitives/define-element';

export function defineStepper() {
  defineElement(STEPPER_SPEC, ({ props, slot }) => {
    const steps = createMemo(() =>
      slot()().filter((node) => node instanceof Element)
    );
    const transition = () =>
      match(props.transition ?? 'fade')
        .with('fade', () => Stepper.transitions.fade)
        .with('slide', () => Stepper.transitions.slide)
        .with('slide-full', () => Stepper.transitions.slideFull)
        .with('scale', () => Stepper.transitions.scale)
        .exhaustive();
    // Every step stays mounted (hidden and inert while not shown), so the
    // page's nodes stay in the document and fields keep their values.
    return (
      <Stepper step={props.step ?? 0} transition={transition()} keepMounted>
        <For each={steps()}>
          {(step) => <Stepper.Step>{step}</Stepper.Step>}
        </For>
      </Stepper>
    );
  });
}

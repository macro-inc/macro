import { EmptyStatePanel } from '@ui/components/EmptyStatePanel';
import { EMPTY_STATE_SPEC } from '../core/specs/empty-state';
import { defineElement } from '../primitives/define-element';
import { hasContent } from '../primitives/display-slots';

export function defineEmptyState() {
  defineElement(EMPTY_STATE_SPEC, ({ props, slot, place }) => {
    const actions = slot('actions');
    const body = slot();
    return (
      <EmptyStatePanel
        title={props.heading}
        description={props.description}
        centered={props.centered}
        primaryActionContent={
          hasContent(actions()) ? place('actions') : undefined
        }
      >
        {hasContent(body()) ? place() : undefined}
      </EmptyStatePanel>
    );
  });
}

import { References } from '@core/component/References';
import { useAttachmentReferencesQuery } from '@queries/storage/attachment-references';
import { type Accessor, type JSX, Show } from 'solid-js';

/**
 * Where this pull request is referenced: channel messages that share it. Same
 * section the document, email, call and agent pages show, hidden until at
 * least one reference exists.
 */
export function PrReferencesContent(props: {
  foreignEntityId: string;
  onOpen?: () => void;
  children: (count: Accessor<number>, content: JSX.Element) => JSX.Element;
}) {
  const references = useAttachmentReferencesQuery(
    () => props.foreignEntityId,
    () => 'foreign'
  );
  const count = () => (references.isSuccess ? references.data.length : 0);

  return (
    <Show when={count() > 0}>
      {props.children(
        count,
        <div class="text-xs">
          <References
            documentId={props.foreignEntityId}
            entityType="foreign"
            onOpen={props.onOpen}
          />
        </div>
      )}
    </Show>
  );
}

import { TextField } from '@ui';
import { isLineBreakInput, singleLineTitle } from './event-form-model';

/** The event title field shared by full and embedded event composers. */
export function EventTitleInput(props: {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  autofocus?: boolean;
}) {
  return (
    <TextField
      class="w-full"
      value={props.value}
      onChange={(title) => props.onChange(singleLineTitle(title))}
      disabled={props.disabled}
    >
      <TextField.TextArea
        variant="title"
        rows={1}
        autoResize
        submitOnEnter
        onBeforeInput={(event) => {
          if (isLineBreakInput(event)) event.preventDefault();
        }}
        placeholder="New event"
        aria-label="Title"
        autofocus={props.autofocus}
      />
    </TextField>
  );
}

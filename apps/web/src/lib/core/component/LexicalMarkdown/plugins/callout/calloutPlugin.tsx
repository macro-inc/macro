/**
 * @file Callout blocks: keeps their children to paragraphs and lists, lets
 * Enter leave them, inserts them, and puts a tone menu on each one's icon.
 */
import { mergeRegister } from '@lexical/utils';
import {
  $exitCalloutOnEnter,
  $isCalloutNode,
  $normalizeCalloutChildren,
  $unwrapCalloutOnBackspace,
  CALLOUT_ICON_CLASS,
  CalloutNode,
  type CalloutTone,
} from '@macro-inc/lexical-core';
import {
  $getNodeByKey,
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_EDITOR,
  COMMAND_PRIORITY_LOW,
  createCommand,
  DELETE_CHARACTER_COMMAND,
  INSERT_PARAGRAPH_COMMAND,
  type LexicalCommand,
  type LexicalEditor,
  type NodeKey,
} from 'lexical';
import type { Accessor } from 'solid-js';
import { Show } from 'solid-js';
import { createStore, type SetStoreFunction } from 'solid-js/store';
import { Portal } from 'solid-js/web';
import { CalloutToneMenu } from '../../component/misc/CalloutTone';
import {
  type AccessoryStore,
  nodeAccessoryPlugin,
} from '../node-accessory/nodeAccessoryPlugin';
import { $turnSelectionIntoCallout } from './calloutSelection';

/** Turns the selected blocks into a callout, with the caret kept inside. */
export const INSERT_CALLOUT_COMMAND: LexicalCommand<CalloutTone | undefined> =
  createCommand('INSERT_CALLOUT_COMMAND');

function setCalloutTone(
  editor: LexicalEditor,
  key: NodeKey,
  tone: CalloutTone
) {
  editor.update(() => {
    const node = $getNodeByKey(key);
    if ($isCalloutNode(node)) node.setTone(tone);
  });
}

type CalloutPluginProps = {
  accessories: AccessoryStore;
  setAccessories: SetStoreFunction<AccessoryStore>;
  isEditable: Accessor<boolean>;
};

function registerCalloutPlugin(
  editor: LexicalEditor,
  props: CalloutPluginProps
) {
  if (!editor.hasNode(CalloutNode)) return () => {};
  const [tones, setTones] = createStore<Record<NodeKey, CalloutTone>>({});

  const toneMenus = nodeAccessoryPlugin({
    klass: CalloutNode,
    store: props.accessories,
    setStore: props.setAccessories,
    component: (accessory) => {
      const mount = accessory.ref.querySelector<HTMLElement>(
        `:scope > .${CALLOUT_ICON_CLASS}`
      );
      return (
        <Show when={mount && tones[accessory.key]}>
          {(tone) => (
            <Portal mount={mount!}>
              <CalloutToneMenu
                tone={tone()}
                editable={props.isEditable()}
                onChange={(next) => setCalloutTone(editor, accessory.key, next)}
              />
            </Portal>
          )}
        </Show>
      );
    },
  });

  return mergeRegister(
    toneMenus(editor),
    editor.registerMutationListener(
      CalloutNode,
      (mutations) => {
        editor.getEditorState().read(() => {
          for (const [key, mutation] of mutations) {
            const node = $getNodeByKey(key);
            if (mutation === 'destroyed' || !$isCalloutNode(node)) {
              setTones(key, undefined!);
              continue;
            }
            setTones(key, node.getTone());
          }
        });
      },
      { skipInitialization: false }
    ),
    editor.registerNodeTransform(CalloutNode, $normalizeCalloutChildren),
    editor.registerCommand(
      INSERT_PARAGRAPH_COMMAND,
      () => {
        const selection = $getSelection();
        return $isRangeSelection(selection) && $exitCalloutOnEnter(selection);
      },
      COMMAND_PRIORITY_LOW
    ),
    editor.registerCommand(
      DELETE_CHARACTER_COMMAND,
      (isBackward) => {
        const selection = $getSelection();
        return (
          isBackward &&
          $isRangeSelection(selection) &&
          $unwrapCalloutOnBackspace(selection)
        );
      },
      COMMAND_PRIORITY_LOW
    ),
    editor.registerCommand(
      INSERT_CALLOUT_COMMAND,
      (tone) => {
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) return false;
        return $turnSelectionIntoCallout(selection, tone);
      },
      COMMAND_PRIORITY_EDITOR
    )
  );
}

export function calloutPlugin(props: CalloutPluginProps) {
  return (editor: LexicalEditor) => registerCalloutPlugin(editor, props);
}

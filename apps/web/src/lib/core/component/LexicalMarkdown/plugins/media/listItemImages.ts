import { $isListItemNode, type ListItemNode } from '@lexical/list';
import { mergeRegister } from '@lexical/utils';
import { $isImageNode, type ImageNode } from '@macro-inc/lexical-core';
import {
  $createNodeSelection,
  $findMatchingParent,
  $getAdjacentNode,
  $getSelection,
  $isNodeSelection,
  $isRangeSelection,
  $setSelection,
  COMMAND_PRIORITY_HIGH,
  COMMAND_PRIORITY_NORMAL,
  INSERT_PARAGRAPH_COMMAND,
  KEY_ARROW_DOWN_COMMAND,
  KEY_BACKSPACE_COMMAND,
  type LexicalEditor,
  type LexicalNode,
} from 'lexical';

function $isSelectableListImage(node: LexicalNode | null): node is ImageNode {
  return (
    node !== null &&
    $isImageNode(node) &&
    $isListItemNode(node.getParent()) &&
    node.isKeyboardSelectable()
  );
}

function $selectedListItem(): ListItemNode | null {
  const selection = $getSelection();
  if (!$isRangeSelection(selection) || !selection.isCollapsed()) return null;
  return $findMatchingParent(selection.anchor.getNode(), $isListItemNode);
}

/** The item whose text ends right above `item`: its previous sibling, or that sibling's last nested item. */
function $itemAbove(item: ListItemNode): ListItemNode | null {
  const previous = item.getPreviousSibling();
  if (!$isListItemNode(previous)) return null;
  const last = previous.getLastDescendant();
  if (!last) return previous;
  return $findMatchingParent(last, $isListItemNode);
}

/**
 * Inserts an image into the list the caret is in, under the current item,
 * without splitting the list. On the empty item Enter leaves after an item,
 * the image goes under the item above and the caret stays on the empty item,
 * so a second Enter leaves the list as usual and an image inserted then sits
 * below the list. Returns false when the caret is not in a list.
 */
export function $insertImageIntoListItem(image: ImageNode): boolean {
  const item = $selectedListItem();
  if (!item) return false;
  if (!item.isEmpty()) {
    item.append(image);
    return true;
  }
  const above = $itemAbove(item);
  if (!above) return false;
  above.append(image);
  return true;
}

function $trailingImages(item: ListItemNode): ImageNode[] {
  const images: ImageNode[] = [];
  let child = item.getLastChild();
  while (child && $isImageNode(child)) {
    images.unshift(child);
    child = child.getPreviousSibling();
  }
  return images;
}

/**
 * Enter in an item with images under it starts the next item below the
 * images, keeping them with the item they belong to. Lexical would otherwise
 * carry the images into the new item.
 */
function $insertParagraphAboveImages(): boolean {
  const item = $selectedListItem();
  if (!item) return false;
  const images = $trailingImages(item);
  if (images.length === 0) return false;
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return false;
  for (const image of images) image.remove();
  selection.insertParagraph();
  item.append(...images);
  return true;
}

export function registerListItemImages(editor: LexicalEditor) {
  return mergeRegister(
    editor.registerCommand(
      INSERT_PARAGRAPH_COMMAND,
      $insertParagraphAboveImages,
      COMMAND_PRIORITY_NORMAL
    ),
    editor.registerCommand(
      KEY_ARROW_DOWN_COMMAND,
      (event) => {
        if (
          event?.shiftKey ||
          event?.altKey ||
          event?.ctrlKey ||
          event?.metaKey
        )
          return false;
        const selection = $getSelection();
        if (!$isRangeSelection(selection) || !selection.isCollapsed())
          return false;
        const image = $getAdjacentNode(selection.focus, false);
        if (!$isSelectableListImage(image)) return false;

        const imageSelection = $createNodeSelection();
        imageSelection.add(image.getKey());
        $setSelection(imageSelection);
        event?.preventDefault();
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    ),
    editor.registerCommand(
      KEY_BACKSPACE_COMMAND,
      (event) => {
        const selection = $getSelection();
        if (
          $isNodeSelection(selection) &&
          selection.getNodes().some($isSelectableListImage)
        ) {
          // Let the media handler remove the image and cancel native deletion
          // so the browser cannot also delete text at the caret.
          event?.preventDefault();
        }
        return false;
      },
      COMMAND_PRIORITY_HIGH
    )
  );
}

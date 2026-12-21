import type { Attachment } from "svelte/attachments";

// Focuses and selects an input's text on mount, without the a11y-flagged
// `autofocus` attribute (rename inputs only appear after an explicit user
// action, so this is not a page-load autofocus).
export const focusAndSelect: Attachment<HTMLInputElement> = (node) => {
  node.focus();
  node.select();
};

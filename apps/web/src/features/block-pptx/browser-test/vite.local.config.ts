// Scratch (not committed): own port, and node_modules symlinked from another worktree.
import { mergeConfig } from 'vite';
import base from './vite.config.ts';
export default mergeConfig(base, {
  server: {
    port: 3128,
    fs: { allow: ['/home/wolf/.herdr/worktrees/macro/wolf-pptx-text-selection'] },
  },
});

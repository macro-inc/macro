import { fileURLToPath } from 'node:url';
import { defineConfig, mergeConfig } from 'vite';
import emailConfig from '../../email-message/browser-test/vite.config';

export default mergeConfig(
  emailConfig,
  defineConfig({
    root: fileURLToPath(new URL('.', import.meta.url)),
  })
);

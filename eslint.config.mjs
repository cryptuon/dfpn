import { defineConfig } from 'eslint/config';
import tsPlugin from '@typescript-eslint/eslint-plugin';

export default defineConfig([
  { ignores: ['**/dist/**', '**/.astro/**', 'target/**'] },
  {
    files: ['**/*.ts'],
    extends: [tsPlugin.configs['flat/recommended']],
    rules: {
      '@typescript-eslint/no-unused-vars': 'warn',
    },
  },
  {
    // The Anchor suite uses Chai property assertions and awaits generated IDL types (#11).
    files: ['tests/dfpn.ts'],
    rules: {
      '@typescript-eslint/ban-ts-comment': 'warn',
      '@typescript-eslint/no-explicit-any': 'warn',
      '@typescript-eslint/no-unused-expressions': 'warn',
    },
  },
]);

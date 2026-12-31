import { configDefaults, defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import { webpAssets } from './scripts/viteWebpAssets.mts'

export default defineConfig({
  plugins: [react(), webpAssets()],
  base: './',
  publicDir: false,
  test: {
    exclude: [
      ...configDefaults.exclude,
      '**/artifacts/**', '**/native/**/target/**', '**/.venv/**', '**/build/**', '**/release/**',
    ],
  },
  server: {
    watch: {
      // Packaging and local captures can generate large trees while Vite runs.
      // None of these directories is renderer source.
      ignored: ['**/native/**/target/**', '**/artifacts/**', '**/build/**', '**/release/**', '**/dist/**', '**/dist-electron/**', '**/.venv/**', '**/.pytest_cache/**', '**/.mypy_cache/**', '**/.ruff_cache/**'],
    },
  },
  build: {outDir: 'dist'},
})

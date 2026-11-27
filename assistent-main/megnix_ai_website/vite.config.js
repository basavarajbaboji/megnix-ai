import { defineConfig } from 'vite';
import { resolve } from 'path';

export default defineConfig({
  root: '.',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(__dirname, 'index.html'),
        docs: resolve(__dirname, 'docs/index.html'),
        download: resolve(__dirname, 'download/index.html'),
        architecture: resolve(__dirname, 'architecture/index.html'),
        changelog: resolve(__dirname, 'changelog/index.html'),
        legal: resolve(__dirname, 'legal/index.html')
      }
    }
  }
});

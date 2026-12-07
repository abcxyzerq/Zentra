import { defineConfig } from 'vite';
import { velaUiSource } from '../scripts/vela-ui-source.mjs';
import { fileURLToPath } from 'node:url';

export default defineConfig({
    root: fileURLToPath(new URL('.', import.meta.url)),
    base: './',
    plugins: [velaUiSource()],
    // The browser preview's way to the news calendar (the desktop shell fetches it itself).
    server: { proxy: { '/ff-calendar': { target: 'https://nfs.faireconomy.media', changeOrigin: true, rewrite: (path) => path.replace(/^\/ff-calendar/, '') } } },
    build: {
        outDir: 'dist',
        emptyOutDir: true,
        target: 'esnext', // top-level await: the preset loads before the chart is built
        rollupOptions: { input: { main: fileURLToPath(new URL('index.html', import.meta.url)), popout: fileURLToPath(new URL('popout.html', import.meta.url)) } },
    },
});

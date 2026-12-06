import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  build: { target: ['es2021', 'chrome105', 'safari15'] },
  server: { port: 5173, strictPort: true },
})

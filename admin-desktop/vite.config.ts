import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig } from 'vite'
import pkg from './package.json' with { type: 'json' }

export default defineConfig({
  base: './',
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  plugins: [react(), tailwindcss()],
  // development in a browser: ADMIN_PROXY=http://127.0.0.1:8799 forwards /api to a local cloud (wrangler dev)
  server: { port: 5174, strictPort: true, proxy: process.env.ADMIN_PROXY ? { '/api': process.env.ADMIN_PROXY } : undefined },
  preview: { port: 5174, proxy: process.env.ADMIN_PROXY ? { '/api': process.env.ADMIN_PROXY } : undefined },
})

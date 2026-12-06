import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'

async function devTools() {
  // Dev only: the mock and the evidence checks never reach a production build.
  if (!('__TAURI_INTERNALS__' in window)) (await import('./lib/dev-mock')).installMock()
  const { install, tampiEvidence } = await import('./lib/evidence')
  install()
  const { invoke } = await import('@tauri-apps/api/core')
  addEventListener('keydown', async (e) => {
    if (!(e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'e')) return
    const r = await tampiEvidence()
    await invoke('save_evidence', { name: `${r.screen}-${r.scheme}-${r.width}x${r.height}-${r.engine}.json`, json: JSON.stringify(r, null, 2) })
  })
}

const start = () => mount(App, { target: document.getElementById('app')! })
// The mock must answer before the first screen asks for anything.
if (import.meta.env.DEV) devTools().then(start)
else start()

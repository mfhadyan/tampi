<script lang="ts">
  import { onMount } from 'svelte'
  import { open } from '@tauri-apps/plugin-dialog'
  import { getCurrentWebview } from '@tauri-apps/api/webview'
  import { forget, imageUrl, model, openDataset, recent, type Dataset, type ModelStatus, type Recent } from '../lib/api'
  import { count } from '../lib/format'
  import Licenses from '../components/Licenses.svelte'

  let { onopen, ready = $bindable(false) }: { onopen: (d: Dataset) => void; ready?: boolean } = $props()

  let status = $state<ModelStatus | null>(null)
  let recents = $state<Recent[]>([])
  let error = $state('')
  let over = $state(false)
  let licenses: ReturnType<typeof Licenses>
  const blocked = $derived(status !== null && !status.found)

  async function openRoot(root: string) {
    if (blocked) return
    error = ''
    try {
      onopen(await openDataset(root))
    } catch (e) {
      error = String(e)
    }
  }

  async function choose() {
    try {
      const picked = await open({ directory: true })
      if (typeof picked === 'string') await openRoot(picked)
    } catch (e) {
      error = String(e)
    }
  }

  async function remove(root: string) {
    try {
      recents = await forget(root)
    } catch (e) {
      error = String(e)
    }
  }

  onMount(() => {
    if (import.meta.env.DEV && new URLSearchParams(location.search).get('state') === 'licenses') licenses.show() // evidence: open on load
    ready = false // Back from Setup remounts Home with the bound flag still true
    Promise.allSettled([
      model().then((m) => (status = m), (e) => (error = String(e))),
      recent().then((r) => (recents = r), (e) => (error = String(e))),
    ]).then(() => (ready = true))
    let off: (() => void) | undefined
    let gone = false
    // Outside the real app (the dev browser) there is no webview to drag onto.
    try {
      getCurrentWebview()
        .onDragDropEvent((e) => {
          const p = e.payload
          over = p.type === 'over' || p.type === 'enter'
          if (p.type === 'drop' && !blocked && p.paths[0]) openRoot(p.paths[0])
        })
        .then((u) => (gone ? u() : (off = u)), () => {})
    } catch {}
    return () => {
      gone = true
      off?.()
    }
  })
</script>

<div class="home">
  <div class="left">
    <div class="intro">
      <p class="word">Tampi</p>
      <p>Finds near-duplicate photos in a dataset and moves the extras to a separate folder.</p>
    </div>
    <div class="drop" class:over>
      Drop a dataset folder here, one subfolder per class
      <button type="button" class="btn primary" disabled={blocked} onclick={choose}>Open folder</button>
    </div>
    <ol class="steps">
      <li>Choose a dataset folder.</li>
      <li>Review the pairs Tampi finds.</li>
      <li>Move the extras. You can undo it.</li>
    </ol>
    <p class="fhelp">Works offline. Nothing is deleted.</p>
    {#if blocked && status}
      <p class="err" role="alert">Tampi's model is missing from {status.path}. Reinstall Tampi, or set TAMPI_MODEL to a model file.</p>
    {:else if error}
      <p class="err" role="alert">{error}</p>
    {/if}
    <button type="button" class="btn ghost sm licenses-btn" onclick={() => licenses.show()}>Licenses</button>
  </div>
  <div class="right">
    <p class="h3">Recent</p>
    {#if ready && recents.length === 0}<p class="empty">Folders you open will be listed here.</p>{/if}
    {#each recents as r (r.root)}
      <div class="rwrap">
        <button type="button" class="recent" disabled={r.missing || blocked} onclick={() => openRoot(r.root)}>
          {#if r.thumb}<img src={imageUrl(r.thumb)} alt="" />{:else}<span class="nothumb"></span>{/if}
          <span class="rtext">
            <span class="t">{r.name}</span>
            <span class="s">{r.parent} · {count(r.images)} images · {count(r.classes)} {r.classes === 1 ? 'class' : 'classes'}</span>
          </span>
          {#if r.missing}<span class="tag stay">Missing</span>{/if}
        </button>
        {#if r.missing}<button type="button" class="btn ghost sm" title="Takes it off this list. No files are touched." onclick={() => remove(r.root)}>Remove</button>{/if}
      </div>
    {/each}
  </div>
</div>

<Licenses bind:this={licenses} />

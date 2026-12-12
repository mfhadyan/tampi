<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog'
  import { checkDest, type Dataset, type Settings } from '../lib/api'
  import { count, estimate, shortPath } from '../lib/format'
  import { baseName, selectedImages } from '../lib/setup'
  import Info from '../components/Info.svelte'
  import Segmented from '../components/Segmented.svelte'

  let { dataset, settings = $bindable(), error = '', onback, onscan }: { dataset: Dataset; settings: Settings; error?: string; onback: () => void; onscan: () => void } = $props()

  let destError = $state('')
  const images = $derived(selectedImages(dataset.classes, settings.classes))
  let checked = $state('') // the Move to folder check_destination accepted; Scan waits for it
  const canScan = $derived(images > 0 && settings.dest !== '' && checked === settings.dest)

  // The default folder is checked on arrival, so a refusal shows now and not after the whole scan.
  $effect(() => {
    const d = settings.dest
    if (!d) return
    checkDest(dataset.root, d).then(
      () => {
        if (settings.dest === d) [checked, destError] = [d, '']
      },
      (e) => {
        if (settings.dest === d) [checked, destError] = ['', String(e).split('\n')[0]]
      },
    )
  })

  async function change() {
    try {
      const picked = await open({ directory: true, defaultPath: dataset.parent })
      if (typeof picked !== 'string') return
      await checkDest(dataset.root, picked)
      settings.dest = picked
      checked = picked
      destError = ''
    } catch (e) {
      destError = String(e).split('\n')[0]
    }
  }
</script>

<div class="setup">
  <div class="classes">
    <div class="chead">
      <p class="h3">Classes</p>
      <Info label="About classes" text="Each subfolder is a class. Photos are only compared with photos in the same class." />
      <span class="grow"></span>
      <button type="button" class="btn ghost sm" onclick={() => (settings.classes = dataset.classes.map((c) => c.name))}>Select all</button>
      <button type="button" class="btn ghost sm" onclick={() => (settings.classes = [])}>None</button>
    </div>
    <div class="path" title={dataset.root}>{shortPath(dataset.root)}</div>
    {#if dataset.classes.length === 0}
      <p class="empty">No images found.</p>
    {:else}
      {#each dataset.classes as c (c.name)}
        <label class="cls"><input type="checkbox" value={c.name} bind:group={settings.classes} />{c.name}<span class="n num">{count(c.image_count)}</span></label>
      {/each}
    {/if}
  </div>
  <div class="opts">
    <div class="field">
      <span class="lab">Sensitivity<Info label="About sensitivity" text="How alike two photos must be to count as duplicates. Strict flags fewer, Loose more. Balanced was right 97% of the time on your labelled pairs." /></span>
      <Segmented legend="Sensitivity" name="sensitivity" bind:value={settings.sensitivity} width="var(--ctl)" options={[{ value: 'strict', label: 'Strict' }, { value: 'balanced', label: 'Balanced' }, { value: 'loose', label: 'Loose' }]} />
    </div>
    <div class="field">
      <span class="lab">Keep<Info label="About keep" text="Which photo in each group stays. The others are moved." /></span>
      <select class="select" aria-label="Keep" bind:value={settings.keep}>
        <option value="resolution">Highest resolution</option>
        <option value="sharpest">Sharpest</option>
        <option value="earliest">Earliest</option>
        <option value="largest">Largest file</option>
      </select>
    </div>
    <div class="field">
      <span class="lab">Mode<Info label="About mode" text="Fast uses every core. Light uses half and about half the memory, so a photo editor can stay open; it can take up to 13% longer. Background uses one, so the computer stays quick while it scans." /></span>
      <Segmented legend="Mode" name="mode" bind:value={settings.mode} width="var(--ctl)" options={[{ value: 'fast', label: 'Fast' }, { value: 'light', label: 'Light' }, { value: 'background', label: 'Background' }]} />
    </div>
    <div class="field">
      <span class="lab">Move to<Info label="About move to" text="Duplicates are moved here, never deleted. It sits next to the dataset so training code doesn't see it. Undo puts them back." /></span>
      <span class="folder">
        <span title={settings.dest}>{settings.dest ? baseName(settings.dest) : 'Choose a folder'}</span>
        <button type="button" class="btn secondary sm" onclick={change}>Change</button>
      </span>
    </div>
    {#if destError}<p class="err ferr" role="alert">{destError}</p>{/if}
  </div>
</div>
<div class="foot">
  <button type="button" class="btn ghost" onclick={onback}>Back</button>
  <span class="grow err" role="alert">{error}</span>
  <span class="hint num">{count(images)} images · {estimate(images, settings.mode)}</span>
  <button type="button" class="btn primary" disabled={!canScan} onclick={onscan}>Scan</button>
</div>

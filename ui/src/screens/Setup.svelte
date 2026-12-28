<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog'
  import { checkDest, lastMove, openDataset, undo, type Dataset, type Settings } from '../lib/api'
  import { className, count, estimate, files, images as imageCount, shortPath } from '../lib/format'
  import { undoAsk, undoneLine } from '../lib/done'
  import { KEEP_HELP, MODE_HELP, SENSITIVITY_HELP, baseName, selectedImages } from '../lib/setup'
  import Confirm from '../components/Confirm.svelte'
  import Info from '../components/Info.svelte'
  import Segmented from '../components/Segmented.svelte'

  let { dataset, settings = $bindable(), moving = $bindable(false), error = '', onback, onscan, onrescan }: { dataset: Dataset; settings: Settings; moving?: boolean; error?: string; onback: () => void; onscan: () => void; onrescan: (d: Dataset) => void } = $props()

  let destError = $state('')
  const images = $derived(selectedImages(dataset.classes, settings.classes))
  let checked = $state('') // the Move to folder check_destination accepted; Scan waits for it
  const canScan = $derived(images > 0 && settings.dest !== '' && checked === settings.dest && !moving)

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

  // An earlier move into this folder can still be undone here, after Done was left or the app was closed.
  let confirm: ReturnType<typeof Confirm>
  let undoable = $state(0)
  let undoNote = $state('')
  let asking = false
  async function countUndoable(d: string) {
    const n = d ? await lastMove(d).catch(() => 0) : 0
    if (settings.dest === d) undoable = n
  }
  const target = $derived(settings.dest) // a rescan replaces settings with the same folder: that must not clear the note
  $effect(() => {
    undoNote = ''
    undoable = 0
    countUndoable(target)
  })

  async function undoLast() {
    if (asking) return
    asking = true
    try {
      if (!(await confirm.ask(undoAsk(undoable)))) return
      moving = true // the window must not close while files are put back
      const d = settings.dest
      undoNote = undoneLine(await undo(d))
      await countUndoable(d)
      onrescan(await openDataset(dataset.root)) // the counts changed
    } catch (e) {
      undoNote = String(e).split('\n')[0]
    } finally {
      asking = moving = false
    }
  }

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
        <label class="cls"><input type="checkbox" value={c.name} bind:group={settings.classes} />{className(c.name)}<span class="n num">{count(c.image_count)}</span></label>
      {/each}
    {/if}
  </div>
  <div class="opts">
    <div class="field">
      <div>
        <span class="lab">Sensitivity<Info label="About sensitivity" text="How alike two photos must be to count as duplicates. In the author's test on 144 photo pairs, 96% of the pairs Balanced flagged were real duplicates. You can change this again on the next screen, without a new scan." /></span>
        <p class="fhelp" aria-live="polite">{SENSITIVITY_HELP[settings.sensitivity]}</p>
      </div>
      <Segmented legend="Sensitivity" name="sensitivity" bind:value={settings.sensitivity} width="var(--ctl)" options={[{ value: 'strict', label: 'Strict' }, { value: 'balanced', label: 'Balanced' }, { value: 'loose', label: 'Loose' }]} />
    </div>
    <div class="field">
      <div>
        <span class="lab">Keep<Info label="About keep" text="Which photo in each group stays. The others are moved." /></span>
        <p class="fhelp" aria-live="polite">{KEEP_HELP[settings.keep]}</p>
      </div>
      <select class="select" aria-label="Keep" bind:value={settings.keep}>
        <option value="resolution">Highest resolution</option>
        <option value="sharpest">Sharpest</option>
        <option value="earliest">Earliest</option>
        <option value="largest">Largest file</option>
      </select>
    </div>
    <div class="field">
      <div>
        <span class="lab">Mode<Info label="About mode" text="Fast uses every core. Light uses half and about half the memory, so a photo editor can stay open; it can take up to 13% longer. Background uses one, so the computer stays quick while it scans." /></span>
        <p class="fhelp" aria-live="polite">{MODE_HELP[settings.mode]}</p>
      </div>
      <Segmented legend="Mode" name="mode" bind:value={settings.mode} width="var(--ctl)" options={[{ value: 'fast', label: 'Fast' }, { value: 'light', label: 'Light' }, { value: 'background', label: 'Background' }]} />
    </div>
    <div class="field">
      <div>
        <span class="lab">Move to<Info label="About move to" text="Duplicates are moved here, never deleted. It sits next to the dataset so training code doesn't see it. Undo puts them back." /></span>
        <p class="fhelp" aria-live="polite">The extras go here. Nothing is deleted.</p>
      </div>
      <span class="folder">
        <span title={settings.dest}>{settings.dest ? baseName(settings.dest) : 'Choose a folder'}</span>
        <button type="button" class="btn secondary sm" disabled={moving} onclick={change}>Change</button>
      </span>
    </div>
    {#if destError}<p class="err ferr" role="alert">{destError}</p>{/if}
    {#if undoable > 0}
      <div class="field">
        <span class="lab">Last move<Info label="About last move" text="These files were moved here before. Undo puts them back in the dataset they came from." /></span>
        <span class="folder">
          <span>{files(undoable)} moved</span>
          <button type="button" class="btn secondary sm" disabled={moving} onclick={undoLast}>Undo last move</button>
        </span>
      </div>
    {/if}
    {#if undoNote}<p class="hint" role="status">{undoNote}</p>{/if}
  </div>
</div>
<div class="foot">
  <button type="button" class="btn ghost" disabled={moving} onclick={onback}>Back</button>
  <span class="grow err" role="alert">{error}</span>
  <span class="hint num">{images > 0 ? `${estimate(images, settings.mode)} · Nothing moves until you review` : dataset.classes.length ? 'Tick at least one class' : ''}</span>
  <button type="button" class="btn primary" disabled={!canScan} onclick={onscan}>{images > 0 ? `Scan ${imageCount(images)}` : 'Scan'}</button>
</div>
<Confirm bind:this={confirm} />

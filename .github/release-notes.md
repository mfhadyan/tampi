Tampi finds near-duplicate photos on your own computer and moves the extras to a folder for you to review. Nothing is deleted, and nothing leaves your machine.

## What's new in 1.1.0

- Better matching. The hash rule now uses a perceptual hash (PHash) and allows 8 differing bits, instead of a difference hash with 4. On the 144 hand-labelled pairs, Balanced finds 92 of the 105 duplicates (91 before) with the same 4 false matches, and Strict finds 83 (79 before) with none. Shifted, cropped and rotated copies that miss their source's group drop from 106 to 57 of 176 at Balanced, and from 73 to 41 at Loose.
- The scan cache from 1.0.0 is rebuilt, so the first scan of a folder takes as long as a new one.
- Review marks the pairs you have moved down past: they turn grey and say Reviewed, and the list shows how many you have reviewed.
- Space shows the pair large across the whole window.
- Clearer wording: each setting says what it does, and Review shows where the files will go before you move them.
- Undo last move is now on the Setup screen too, so you can undo after leaving the Done screen.
- Images that could not be read are listed in Review, with the reason.
- If a move stops partway, the app says how many files moved and lets you undo them.
- An image that needs more than 512 MB of memory to open (about 1 GB for a JPEG) is skipped instead of using up the computer's memory.

## Downloads

- Windows (64-bit): the `.exe` installer.
- macOS (Apple chips): the `.dmg` file.
- Intel Macs: there is no installer. Build from source.

The model is bundled in both installers, so there is nothing else to download.

## First launch

The installers are not signed, so both systems warn you the first time.

- Windows: SmartScreen shows "Windows protected your PC". Choose More info, then Run anyway.
- macOS: open the app once, then go to System Settings, Privacy & Security, and choose Open Anyway.

## Licenses

The code is under the MIT license. The bundled model is under the DINOv3 License (`LICENSE-DINOv3`). Both texts are in the app, under Licenses on the Home screen.

## Known gaps

- Camera photos (12 to 24 MP) scan 1.5 to 1.9 times faster than before, not the 4 times we aimed for.
- Their peak memory is 471 to 1,005 MB in Fast mode, against a goal of 400 MB. Light mode uses 208 to 681 MB.
- One synthetic test (section 9.1) is still ignored.
- Nobody has tried a machine with 4 GB of RAM.

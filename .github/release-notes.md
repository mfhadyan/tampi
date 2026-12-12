Tampi finds near-duplicate photos on your own computer and moves the extras to a folder for you to review. Nothing is deleted, and nothing leaves your machine.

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

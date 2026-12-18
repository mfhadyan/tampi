; Hooks for the Windows installer (bundle.windows.nsis.installerHooks in windows.conf.json).

!macro NSIS_HOOK_POSTINSTALL
  ; Tell Explorer that icons changed (SHCNE_ASSOCCHANGED, SHCNF_FLUSH), so an upgrade
  ; shows the new app icon on the taskbar at once. Tauri only sends this when it
  ; registers file types, and Tampi registers none.
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)"
!macroend

; Tauri NSIS installer hooks (bundle > windows > nsis > installerHooks).
;
; Macro runs the bundled macrod.exe from the install directory, and Windows
; cannot replace or delete an executable while it runs. The template stops
; Macro.exe itself; macrod exits soon after its parent, but not always before
; the installer reaches its file. Stop whatever runs that exact file first,
; through Restart Manager. A separately installed macrod elsewhere on the
; machine is a different file and keeps running.
;
; Not every bundler template includes the Restart Manager header (the
; tauri-cli release CI builds with stops Macro by process name instead), so
; include it here; its include guard makes a second include a no-op.
!include "Win\RestartManager.nsh"

!macro MacroStopBundledMacrod
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 != ""
    !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\macrod.exe"
    ${If} $0 = 0
      System::Call 'RSTRTMGR::RmShutdown(p R0, i ${RmForceShutdown}, p 0) i .r0'
    ${EndIf}
    !insertmacro RestartManager_EndSession $R0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro MacroStopBundledMacrod
!macroend

; Windows keeps a desktop app's notifications in Action Center, where they can
; still be clicked after the banner is gone or Macro has quit, only when its
; Start menu shortcut names a toast activator. The bundler sets the shortcut's
; AppUserModelID but no activator. Macro's toasts open their macro:// launch URI
; (protocol activation), so this CLSID is a placeholder that no COM server
; registers. Keep it fixed: the smoke check (windows_installer_smoke.ps1)
; expects it. This runs on updates too, which keep the existing shortcut.
!define MACRO_TOAST_ACTIVATOR_CLSID "{C7ABC977-B71E-4CDD-A731-C11732A64F4C}"

!macro MacroSetToastActivator shortcut
  ${If} ${FileExists} "${shortcut}"
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
    ${If} $0 P<> 0
      ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
      ${If} $1 P<> 0
        ${IPersistFile::Load} $1 '("${shortcut}", ${STGM_READWRITE})'
        ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}",.r2)'
        ${If} $2 P<> 0
          ; VT_CLSID holds a pointer to the GUID.
          System::Call '*(&g16 "${MACRO_TOAST_ACTIVATOR_CLSID}")p.r3'
          System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ToastActivatorCLSID})p.r4'
          !if "${NSIS_PTR_SIZE}" > 4
            System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_CLSID},,&i8 $3)p.r5'
          !else
            System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_CLSID},,&i4 $3)p.r5'
          !endif
          ${IPropertyStore::SetValue} $2 '($4,$5)'

          System::Free $3
          System::Free $4
          System::Free $5
          ${IPropertyStore::Commit} $2 ""
          ${IUnknown::Release} $2 ""
          ${IPersistFile::Save} $1 '("${shortcut}",1)'
        ${EndIf}
        ${IUnknown::Release} $1 ""
      ${EndIf}
      ${IUnknown::Release} $0 ""
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro MacroSetToastActivator "$SMPROGRAMS\${PRODUCTNAME}.lnk"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro MacroStopBundledMacrod
!macroend

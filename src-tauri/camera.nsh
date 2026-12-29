; Puts the camera for Zoom, OBS and other apps in place, and takes it away again.
; Windows' camera service loads it, so it must be installed for the whole computer.
; The number is CLSID_CAMERA in crates/vcam/src/source.rs. A test compares them.
!define CAMERA "Software\Classes\CLSID\{7D1C2F0E-5B0A-4C1E-9D4E-2A6B8F3C71E5}"

!macro NSIS_HOOK_PREINSTALL
  ; Over an older version: let a running copy finish and release the camera, instead of ending it by force.
  IfFileExists "$INSTDIR\better-gocam.exe" 0 +3
    ExecWait '"$INSTDIR\better-gocam.exe" --quit'
    Sleep 2500
  ; The service may still hold the old file. Windows allows renaming it, so an update never needs a restart.
  Delete "$INSTDIR\vcam.old"
  Rename "$INSTDIR\vcam.dll" "$INSTDIR\vcam.old"
  Delete /REBOOTOK "$INSTDIR\vcam.old"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  SetRegView 64
  WriteRegStr HKLM "${CAMERA}" "" "Better GoCam"
  WriteRegStr HKLM "${CAMERA}\InprocServer32" "" "$INSTDIR\vcam.dll"
  WriteRegStr HKLM "${CAMERA}\InprocServer32" "ThreadingModel" "Both"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Lets a running copy finish a recording and release the camera first.
  ExecWait '"$INSTDIR\better-gocam.exe" --quit'
  Sleep 2500
  ExecWait '"$INSTDIR\better-gocam.exe" --remove-camera'
  SetRegView 64
  DeleteRegKey HKLM "${CAMERA}"
  Rename "$INSTDIR\vcam.dll" "$INSTDIR\vcam.old"
  Delete /REBOOTOK "$INSTDIR\vcam.old"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Start with Windows
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Better GoCam"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "better-gocam"
!macroend

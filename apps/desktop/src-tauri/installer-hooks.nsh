!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Microsoft\Edge\NativeMessagingHosts\app.flowvideo.bridge" "" "$INSTDIR\resources\edge-host.json"
!macroend
!macro NSIS_HOOK_PREUNINSTALL
  ReadRegStr $0 HKCU "Software\Microsoft\Edge\NativeMessagingHosts\app.flowvideo.bridge" ""
  ${If} $0 == "$INSTDIR\resources\edge-host.json"
    DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\app.flowvideo.bridge"
  ${EndIf}
!macroend

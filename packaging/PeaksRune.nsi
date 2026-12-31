; Current-user, side-by-side installation. The vault and Electron live elsewhere.
Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "Win\COM.nsh"
!include "${MANIFEST}"

!define NAME "Peaks Rune"
!define FOLDER "$LOCALAPPDATA\Programs\Peaks Rune\build-${BUILD_ID}"
!define CHECK "$TEMP\Peaks-Rune-verify-${BUILD_ID}"
!define PRODUCT "Software\Peaks Rune"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PeaksRune-${BUILD_ID}"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Name "${NAME} ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "${FOLDER}"
SetCompressor /SOLID lzma
SetCompressorDictSize 32
ShowInstDetails nevershow
ShowUninstDetails nevershow
VIProductVersion "${WINDOWS_VERSION}"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Peaks contributors"
!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "Install Peaks Rune for this Windows account. Your existing Peaks app, saved accounts and match history will stay in place.$\r$\n$\r$\nQuit any earlier Peaks Rune build from its tray icon before opening this version."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "Open Peaks Rune from your desktop or Start menu. If an older copy is running, quit it from the tray first."
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Var verify
Var desktopLink
Var menuLink

!macro BackupLink LINK FILE
  ${If} ${FileExists} "${LINK}"
    System::Call 'kernel32::CopyFileW(w "${LINK}", w "$INSTDIR\${FILE}", i 1) i .r4'
    ${If} $4 == 0
      Goto failed
    ${EndIf}
  ${EndIf}
!macroend

; Never replace a shortcut that has since been deleted or pointed elsewhere.
!macro RestoreLink LINK FILE
  ${If} ${FileExists} "${LINK}"
    StrCpy $5 "${LINK}"
    StrCpy $6 ""
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r2 ""
    ${If} $2 P<> 0
      ${IUnknown::QueryInterface} $2 '("${IID_IPersistFile}",.r3)'
      ${If} $3 P<> 0
        ${IPersistFile::Load} $3 '(r5,0).r4'
        ${If} $4 == 0
          ${IShellLink::GetPath} $2 '(.r6,${NSIS_MAX_STRLEN},0,4)'
        ${EndIf}
        ${IUnknown::Release} $3 ""
      ${EndIf}
      ${IUnknown::Release} $2 ""
    ${EndIf}
    ${If} $6 == "$INSTDIR\Peaks Rune.exe"
      ${If} $1 == ""
      ${OrIf} ${FileExists} "$1\Peaks Rune.exe"
        ${If} ${FileExists} "$INSTDIR\${FILE}"
          System::Call 'kernel32::CopyFileW(w "$INSTDIR\${FILE}", w r5, i 0) i .r4'
          ${If} $4 == 0
            SetErrorLevel 16
            Abort
          ${EndIf}
        ${Else}
          Delete "${LINK}"
        ${EndIf}
      ${Else}
        Delete "${LINK}"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

Function .onInit
  SetShellVarContext current
  StrCpy $INSTDIR "${FOLDER}"
  StrCpy $verify "0"
  StrCpy $desktopLink "$DESKTOP\Peaks Rune.lnk"
  StrCpy $menuLink "$SMPROGRAMS\Peaks Rune.lnk"
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/VERIFY" $R1
  ${IfNot} ${Errors}
    StrCpy $verify "1"
    StrCpy $INSTDIR "${CHECK}"
    StrCpy $desktopLink "$INSTDIR\Desktop-test.lnk"
    StrCpy $menuLink "$INSTDIR\Menu-test.lnk"
  ${Else}
    ; Silent deployment is explicit so a typo in verification cannot install.
    ${If} ${Silent}
      ClearErrors
      ${GetOptions} $R0 "/INSTALL" $R1
      ${If} ${Errors}
        SetErrorLevel 11
        Abort
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ; Never repair in place or remove a previous installation.
  IfFileExists "$INSTDIR\*.*" 0 done
    MessageBox MB_ICONSTOP|MB_OK "This build already exists. Open the installed copy or uninstall this version before reinstalling." /SD IDOK
    SetErrorLevel 12
    Abort
  done:
FunctionEnd

Section "Peaks Rune"
  SetOutPath "$INSTDIR"
  SetOverwrite off
  ClearErrors
  !insertmacro InstallRuneFiles
  IfErrors failed
  SetOutPath "$INSTDIR"
  IfFileExists "$INSTDIR\Peaks Rune.exe" 0 failed
  IfFileExists "$INSTDIR\_internal\peaks-rune-daily.exe" 0 failed
  IfFileExists "$INSTDIR\_internal\peaks-webdriver.exe" 0 failed
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  IfErrors failed
  SetOutPath "$INSTDIR"
  ${If} $verify == "0"
    ReadRegStr $0 HKCU "${PRODUCT}" "Active"
    ClearErrors
    WriteINIStr "$INSTDIR\previous.ini" "Rune" "Build" "$0"
    IfErrors failed
  ${Else}
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/PREVIOUS" $R1
    ${IfNot} ${Errors}
      CreateShortCut "$desktopLink" "$WINDIR\explorer.exe"
      IfErrors failed
    ${EndIf}
  ${EndIf}
  !insertmacro BackupLink "$desktopLink" "PreviousDesktop.lnk"
  !insertmacro BackupLink "$menuLink" "PreviousMenu.lnk"
  ClearErrors
  CreateShortCut "$desktopLink" "$INSTDIR\Peaks Rune.exe" "" "$INSTDIR\Peaks Rune.exe" 0
  CreateShortCut "$menuLink" "$INSTDIR\Peaks Rune.exe" "" "$INSTDIR\Peaks Rune.exe" 0
  IfErrors failed
  ${If} $verify == "0"
    WriteRegStr HKCU "${PRODUCT}" "Active" "$INSTDIR"
    WriteRegStr HKCU "${REGKEY}" "DisplayName" "${NAME} ${VERSION}"
    WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${REGKEY}" "Publisher" "Peaks"
    WriteRegStr HKCU "${REGKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\Peaks Rune.exe"
    WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${REGKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1
    WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${REGKEY}" "EstimatedSize" ${SIZE_KB}
    IfErrors failed
  ${EndIf}
  Goto done
  failed:
    MessageBox MB_ICONSTOP|MB_OK "Peaks Rune could not be installed. Check free disk space and Windows folder permissions." /SD IDOK
    SetErrorLevel 13
    Abort
  done:
SectionEnd

Function un.onInit
  SetShellVarContext current
  StrCpy $verify "0"
  ${If} $INSTDIR == "${CHECK}"
    StrCpy $verify "1"
  ${ElseIf} $INSTDIR != "${FOLDER}"
    SetErrorLevel 14
    Abort
  ${EndIf}
  ; Refuse partial removal while the supervisor or native window is open.
  IfFileExists "$INSTDIR\Peaks Rune.exe" 0 checkUI
  ClearErrors
  FileOpen $0 "$INSTDIR\Peaks Rune.exe" a
  IfErrors busy
  FileClose $0
  checkUI:
  IfFileExists "$INSTDIR\_internal\peaks-rune-daily.exe" 0 done
  ClearErrors
  FileOpen $0 "$INSTDIR\_internal\peaks-rune-daily.exe" a
  IfErrors busy
  FileClose $0
  IfFileExists "$INSTDIR\_internal\peaks-webdriver.exe" 0 done
  ClearErrors
  FileOpen $0 "$INSTDIR\_internal\peaks-webdriver.exe" a
  IfErrors busy
  FileClose $0
  Goto done
  busy:
    MessageBox MB_ICONSTOP|MB_OK "Quit Peaks Rune from its tray icon before uninstalling." /SD IDOK
    SetErrorLevel 15
    Abort
  done:
FunctionEnd

Section "Uninstall"
  ${If} $verify == "1"
    StrCpy $1 ""
    !insertmacro RestoreLink "$INSTDIR\Desktop-test.lnk" "PreviousDesktop.lnk"
    !insertmacro RestoreLink "$INSTDIR\Menu-test.lnk" "PreviousMenu.lnk"
  ${Else}
    ReadRegStr $0 HKCU "${PRODUCT}" "Active"
    ${If} $0 == $INSTDIR
      ReadINIStr $1 "$INSTDIR\previous.ini" "Rune" "Build"
      !insertmacro RestoreLink "$DESKTOP\Peaks Rune.lnk" "PreviousDesktop.lnk"
      !insertmacro RestoreLink "$SMPROGRAMS\Peaks Rune.lnk" "PreviousMenu.lnk"
      DeleteRegValue HKCU "${PRODUCT}" "Active"
      ${If} $1 != ""
      ${AndIf} ${FileExists} "$1\Peaks Rune.exe"
        WriteRegStr HKCU "${PRODUCT}" "Active" "$1"
      ${EndIf}
    ${EndIf}
    ReadRegStr $0 HKCU "${RUN}" "${NAME}"
    ${If} $0 == '"$INSTDIR\Peaks Rune.exe" --peaks-startup'
      DeleteRegValue HKCU "${RUN}" "${NAME}"
    ${EndIf}
    DeleteRegKey HKCU "${REGKEY}"
    DeleteRegKey /ifempty HKCU "${PRODUCT}"
    Delete "$INSTDIR\previous.ini"
  ${EndIf}
  Delete "$INSTDIR\PreviousDesktop.lnk"
  Delete "$INSTDIR\PreviousMenu.lnk"
  ; The compile-time manifest is exact. Keep user-created files and all profiles.
  !insertmacro RemoveRuneFiles
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd

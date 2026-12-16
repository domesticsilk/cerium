; Per-user installer for Cerium. Registers file associations as an option in
; Windows Settings; it never claims a default handler silently.

Unicode true
RequestExecutionLevel user

!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef APP_VERSION
    !define APP_VERSION "0.4.0"
!endif
!ifndef SOURCE_DIR
    !error "SOURCE_DIR is required"
!endif
!ifndef OUT_FILE
    !error "OUT_FILE is required"
!endif
!ifndef ICON_FILE
    !define ICON_FILE "cerium.ico"
!endif

!define APP_NAME "Cerium"
!define APP_PUBLISHER "Cerium"
!define APP_EXE "cerium.exe"
!define APP_PROGID "Cerium.Video"
!define APP_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Cerium"

Name "${APP_NAME}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Cerium"
InstallDirRegKey HKCU "Software\Cerium" "InstallDir"
BrandingText "${APP_NAME}"
SetCompressor /SOLID lzma

VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileDescription" "${APP_NAME} installer"
VIAddVersionKey "FileVersion" "${APP_VERSION}.0"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

!macro RegisterExtension EXT
    WriteRegStr HKCU "Software\Classes\${EXT}\OpenWithProgids" "${APP_PROGID}" ""
    WriteRegStr HKCU "Software\Cerium\Capabilities\FileAssociations" "${EXT}" "${APP_PROGID}"
!macroend

!macro UnregisterExtension EXT
    DeleteRegValue HKCU "Software\Classes\${EXT}\OpenWithProgids" "${APP_PROGID}"
    DeleteRegValue HKCU "Software\Cerium\Capabilities\FileAssociations" "${EXT}"
!macroend

Var WaitPid
Var Relaunch

Function .onInit
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/LAUNCH" $R1
    IfErrors +2
        StrCpy $Relaunch "1"
    ClearErrors
    ${GetOptions} $R0 "/WAITPID=" $R1
    IfErrors +2
        StrCpy $WaitPid $R1
FunctionEnd

Section "Cerium" SecMain
    SetShellVarContext current
    StrCmp $WaitPid "" wait_done
    StrCpy $2 0
    wait_loop:
        System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i $WaitPid) p .r0'
        StrCmp $0 0 wait_done
        System::Call 'kernel32::WaitForSingleObject(p r0, i 1000) i .r1'
        System::Call 'kernel32::CloseHandle(p r0)'
        IntOp $2 $2 + 1
        IntCmp $2 60 wait_done wait_loop wait_done
    wait_done:
    SetOutPath "$INSTDIR"
    File "${SOURCE_DIR}\${APP_EXE}"
    File "${SOURCE_DIR}\libmpv-2.dll"
    File "${SOURCE_DIR}\LICENSE"
    File "${SOURCE_DIR}\NOTICE"
    File "${SOURCE_DIR}\THIRD-PARTY.txt"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    WriteRegStr HKCU "Software\Cerium" "InstallDir" "$INSTDIR"

    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe"

    ; ProgID and capabilities are visible to "Open with" and Default Apps.
    WriteRegStr HKCU "Software\Classes\${APP_PROGID}" "" "Cerium video"
    WriteRegStr HKCU "Software\Classes\${APP_PROGID}\DefaultIcon" "" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKCU "Software\Classes\${APP_PROGID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
    WriteRegStr HKCU "Software\Classes\${APP_PROGID}\shell\play" "" "Play with Cerium"
    WriteRegStr HKCU "Software\Classes\${APP_PROGID}\shell\play\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

    WriteRegStr HKCU "Software\Cerium\Capabilities" "ApplicationName" "${APP_NAME}"
    WriteRegStr HKCU "Software\Cerium\Capabilities" "ApplicationDescription" "A quiet, reliable media player"
    WriteRegStr HKCU "Software\Cerium\Capabilities" "ApplicationIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKCU "Software\RegisteredApplications" "${APP_NAME}" "Software\Cerium\Capabilities"

    !insertmacro RegisterExtension ".mp4"
    !insertmacro RegisterExtension ".mkv"
    !insertmacro RegisterExtension ".webm"
    !insertmacro RegisterExtension ".avi"
    !insertmacro RegisterExtension ".mov"
    !insertmacro RegisterExtension ".m4v"
    !insertmacro RegisterExtension ".mpg"
    !insertmacro RegisterExtension ".mpeg"
    !insertmacro RegisterExtension ".ts"
    !insertmacro RegisterExtension ".m2ts"
    !insertmacro RegisterExtension ".ogv"
    !insertmacro RegisterExtension ".flv"
    !insertmacro RegisterExtension ".3gp"
    !insertmacro RegisterExtension ".wmv"
    !insertmacro RegisterExtension ".mp3"
    !insertmacro RegisterExtension ".flac"
    !insertmacro RegisterExtension ".ogg"
    !insertmacro RegisterExtension ".opus"
    !insertmacro RegisterExtension ".m4a"
    !insertmacro RegisterExtension ".aac"
    !insertmacro RegisterExtension ".wav"
    !insertmacro RegisterExtension ".wma"

    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${APP_UNINSTALL_KEY}" "EstimatedSize" $0
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${APP_UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${APP_UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${APP_UNINSTALL_KEY}" "NoRepair" 1

    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'
    StrCmp $Relaunch "" no_launch
        Exec '"$INSTDIR\${APP_EXE}"'
    no_launch:
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
    RMDir "$SMPROGRAMS\${APP_NAME}"

    !insertmacro UnregisterExtension ".mp4"
    !insertmacro UnregisterExtension ".mkv"
    !insertmacro UnregisterExtension ".webm"
    !insertmacro UnregisterExtension ".avi"
    !insertmacro UnregisterExtension ".mov"
    !insertmacro UnregisterExtension ".m4v"
    !insertmacro UnregisterExtension ".mpg"
    !insertmacro UnregisterExtension ".mpeg"
    !insertmacro UnregisterExtension ".ts"
    !insertmacro UnregisterExtension ".m2ts"
    !insertmacro UnregisterExtension ".ogv"
    !insertmacro UnregisterExtension ".flv"
    !insertmacro UnregisterExtension ".3gp"
    !insertmacro UnregisterExtension ".wmv"
    !insertmacro UnregisterExtension ".mp3"
    !insertmacro UnregisterExtension ".flac"
    !insertmacro UnregisterExtension ".ogg"
    !insertmacro UnregisterExtension ".opus"
    !insertmacro UnregisterExtension ".m4a"
    !insertmacro UnregisterExtension ".aac"
    !insertmacro UnregisterExtension ".wav"
    !insertmacro UnregisterExtension ".wma"

    DeleteRegKey HKCU "Software\Classes\${APP_PROGID}"
    DeleteRegKey HKCU "Software\Cerium"
    DeleteRegValue HKCU "Software\RegisteredApplications" "${APP_NAME}"
    DeleteRegKey HKCU "${APP_UNINSTALL_KEY}"

    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\libmpv-2.dll"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\NOTICE"
    Delete "$INSTDIR\THIRD-PARTY.txt"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"

    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'
SectionEnd

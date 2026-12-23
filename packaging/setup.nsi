; The installer for one user, without admin rights. build.mjs runs this with /DFILES, /DVERSION, /DNUMBERS, /DICON and /DOUT.
; /DTRY makes one for tests: no registry, no start menu, and /DTRYDATA instead of the folder with the user's chats.
;
; Two rules that everything here serves:
; - A working agent is never stopped. Setup asks the engine to stop, and it only does so when no agent works and nothing
;   is being merged. Otherwise setup waits until it is gone by itself.
; - Chats are only deleted when the user ticks the box. What Savrion moved aside before an agent could delete it has a box
;   of its own.
;
; Without windows: /S. To uninstall with the chats too: /DELETECHATS, and /DELETEHELD next to it for what was moved aside.
; Savrion's own updater starts it with /S /UPDATE /R /D=<folder>. /R starts Savrion after it, also when this didn't work and the
; old version is still there. /TRAY next to it: without a window, because it had none. With /UPDATE it leaves the reason in
; update\refused.txt when it changed nothing, and Savrion says it (REFUSED in apps/desktop/src/update.rs).
; Exit code 2: Windows is too old. 3: Savrion was still working, or its files were in use. 4: this version is older. 5: files couldn't be written. 6: folder conflict.
Unicode true
SetCompressor /SOLID lzma
ManifestDPIAware true
RequestExecutionLevel user
Name "Savrion"
OutFile "${OUT}"
BrandingText " "
AutoCloseWindow true
VIProductVersion "${NUMBERS}"
VIFileVersion "${NUMBERS}"
VIAddVersionKey ProductName "Savrion"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey FileDescription "Savrion setup"
VIAddVersionKey LegalCopyright "Apache-2.0"
!ifdef SIGN
  ; Signs the uninstaller while setup is made. See docs/RELEASE.md.
  !uninstfinalize '${SIGN} "%1"'
!endif

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Savrion"
InstallDir "$LOCALAPPDATA\Programs\Savrion"
!ifdef TRY
  !define DATA "${TRYDATA}"
!else
  ; The same folder as in crates/engine/src/place.rs.
  !define DATA "$LOCALAPPDATA\Savrion"
  InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
!endif
; Seconds to wait when there are no windows
!ifdef TRY
  !define PATIENCE 8
!else
  !define PATIENCE 120
!endif

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include WordFunc.nsh
!include WinVer.nsh
!include StrFunc.nsh
${StrStr}
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"

Var Why         ; what still runs: "window", "engine" or nothing
Var LockWindow
Var LockEngine
Var Text
Var Box
Var Old         ; the version that is already here, or nothing
Var Older       ; 1 when this one is older than that
Var Restart     ; 1 when Savrion has to be started after this
Var Tray        ; " --tray" when that is without a window
Var Elsewhere   ; the user's own SAVRION_DATA, or nothing
Var Update      ; 1 when Savrion's own updater started this
Var DeleteData
Var DeleteHeld  ; 1 when what was moved aside may go too
Var Held        ; how much that is, such as "3 things, 3.0 GB", or nothing
Var HeldBox
Var Left        ; what couldn't be deleted
Var Failed
Var Staging ; 1 only while unpacking over a verified install, before any swap
Var StageCheck ; checking staging paths, or blocked and checking only the original files
Var Retry       ; the staging folders belong to setup, independently of the destination files
Var Accepted    ; destination names already present and approved by the last CheckDestination
Var Tries       ; how often setup looked; every fifth time it asks the engine to stop
Var Reason      ; what the engine said when it didn't stop
Var Refused     ; why this update changes nothing, one word for Savrion

; ---- Is Savrion running? In setup and in the uninstaller ----

; The window and the engine each hold a lock on a file. Setup takes both, so neither can start halfway.
!macro TryLock file handle name
  ${If} $Why == ""
    StrCpy ${handle} -1
    ${If} ${FileExists} "${DATA}\*.*"
      System::Call 'kernel32::CreateFileW(w "${DATA}\${file}", i 0xC0000000, i 7, p 0, i 4, i 0x80, p 0) p .s'
      Pop ${handle}
      ${If} ${handle} <> -1
        System::Call 'kernel32::LockFile(p ${handle}, i 0, i 0, i -1, i -1) i .s'
        Pop $0
        ${If} $0 = 0
          StrCpy $Why "${name}"
        ${EndIf}
      ${Else}
        ; Another program may have opened the lock without sharing it.
        StrCpy $Why "lock"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

; Windows doesn't let anyone write to a program that runs. This comes first, because it also sees an engine that keeps its
; data elsewhere, and because taking a lock every second could get in the way of a window that is just starting.
!macro InUse file name
  ${If} $Why == ""
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${file}", i 0x40000000, i 7, p 0, i 3, i 0, p 0) p .s ?e'
    Pop $0
    Pop $1
    ${If} $1 <> -1
      System::Call 'kernel32::CloseHandle(p $1)'
    ${ElseIf} $0 = 32
      StrCpy $Why "${name}"
    ${ElseIf} $0 <> 2
    ${AndIf} $0 <> 3
      ; Only a missing file or folder means there is no program to check.
      StrCpy $Why "lock"
    ${EndIf}
  ${EndIf}
!macroend

; The engine finds its data the same way as setup. What setup starts later gets back what the user had: with SAVRION_DATA,
; Savrion thinks that it's in a test.
!macro Data
  ReadEnvStr $Elsewhere "SAVRION_DATA"
  System::Call 'kernel32::SetEnvironmentVariable(t "SAVRION_DATA", t "${DATA}")'
!macroend
!macro DataBack
  ${If} $Elsewhere == ""
    System::Call 'kernel32::SetEnvironmentVariable(t "SAVRION_DATA", p 0)'
  ${Else}
    System::Call 'kernel32::SetEnvironmentVariable(t "SAVRION_DATA", t "$Elsewhere")'
  ${EndIf}
!macroend

; Back would lead to a page that was skipped.
!macro NoBack
  GetDlgItem $0 $HWNDPARENT 3
  ShowWindow $0 ${SW_HIDE}
!macroend

!macro Running un
  Function ${un}Release
    ${If} $LockWindow > 0
      System::Call 'kernel32::CloseHandle(p $LockWindow)'
    ${EndIf}
    ${If} $LockEngine > 0
      System::Call 'kernel32::CloseHandle(p $LockEngine)'
    ${EndIf}
    StrCpy $LockWindow 0
    StrCpy $LockEngine 0
  FunctionEnd

  ; Sets $Why. When nothing runs, the locks are ours until Release. An engine where no agent works is asked to stop.
  Function ${un}Look
    Call ${un}Check
    ${If} $Why == "engine"
      IntOp $0 $Tries % 5
      IntOp $Tries $Tries + 1
      ${If} $0 = 0
      ${AndIf} ${FileExists} "$INSTDIR\savrion-engine.exe"
        !insertmacro Data
        nsExec::ExecToStack '"$INSTDIR\savrion-engine.exe" --stop'
        !insertmacro DataBack
        Pop $0
        Pop $Reason
        ${If} $0 == 0
          StrCpy $Reason ""
          Call ${un}Check
        ${EndIf}
      ${EndIf}
    ${EndIf}
  FunctionEnd

  Function ${un}Check
    Call ${un}Release
    StrCpy $Why ""
    !insertmacro InUse "savrion.exe" "window"
    !insertmacro InUse "savrion-engine.exe" "engine"
    ; It writes down what is said in the window, and ends with it.
    !insertmacro InUse "savrion-dictation.exe" "window"
    !insertmacro TryLock "window.lock" $LockWindow "window"
    !insertmacro TryLock "engine.lock" $LockEngine "engine"
    ${If} $Why != ""
      ; The user must be able to open Savrion, because an agent may wait for an answer.
      Call ${un}Release
    ${EndIf}
  FunctionEnd

  Function ${un}WaitPage
    !if "${un}" == ""
      Call CheckDestination
    !endif
    Call ${un}Look
    ${If} $Why == ""
      Abort ; nothing to wait for, so this page is skipped
    ${EndIf}
    !insertmacro MUI_HEADER_TEXT "Waiting for Savrion" "No agent is stopped, and nothing has changed yet."
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 100% ""
    Pop $Text
    Call ${un}Say
    !insertmacro NoBack
    GetDlgItem $0 $HWNDPARENT 1
    EnableWindow $0 0
    ${NSD_CreateTimer} ${un}Tick 1000
    nsDialogs::Show
  FunctionEnd

  Function ${un}Say
    ${If} $Why == "lock"
      ${NSD_SetText} $Text "Setup can't check whether Savrion is still working. Close other programs using its files or choose Cancel and try again later."
    ${ElseIf} $Why == "window"
      ${NSD_SetText} $Text "Savrion is still open. Click its icon in the tray, next to the clock, and choose Quit. Then this goes on by itself.$\r$\n$\r$\nClosing the window isn't enough: it only hides it, so that agents can go on.$\r$\n$\r$\nChoose Cancel to do this another time."
    ${Else}
      ${NSD_SetText} $Text "Savrion's engine is still running, because an agent is working or waits for your answer.$\r$\n$Reason$\r$\n$\r$\nThis goes on by itself when it's done. You can open Savrion to see it, or stop the agent there.$\r$\n$\r$\nChoose Cancel to do this another time."
    ${EndIf}
  FunctionEnd

  Function ${un}Tick
    Push $Why
    Call ${un}Look
    Pop $0
    ${If} $Why == ""
      ${NSD_KillTimer} ${un}Tick
      GetDlgItem $0 $HWNDPARENT 1
      EnableWindow $0 1
      SendMessage $HWNDPARENT 0x408 1 0 ; the next page
    ${ElseIf} $Why != $0
      Call ${un}Say
    ${EndIf}
  FunctionEnd

  ; Without windows there is nobody to ask. It waits two minutes, then gives up and changes nothing.
  Function ${un}WaitSilently
    StrCpy $2 0
    ${Do}
      Call ${un}Look
      ${If} $Why == ""
        ${ExitDo}
      ${EndIf}
      ${If} $2 >= ${PATIENCE}
        !if "${un}" == ""
          ; Also when a file can't be looked at. A Savrion that still runs keeps window.lock, and then a second one
          ; only shows the first, so this never starts two.
          ${If} $Why == "lock"
            !insertmacro Tell "locked"
          ${Else}
            !insertmacro Tell "busy"
          ${EndIf}
          Call Again
        !endif
        SetErrorLevel 3
        Quit
      ${EndIf}
      Sleep 1000
      IntOp $2 $2 + 1
    ${Loop}
  FunctionEnd
!macroend
; Before Savrion is started again, because it reads this right away.
!macro Tell why
  StrCpy $Refused "${why}"
  Call TellWhy
!macroend
Function TellWhy
  ${If} $Update = 1
  ${AndIf} ${FileExists} "${DATA}\update\*.*"
    Push $0
    ClearErrors
    FileOpen $0 "${DATA}\update\refused.txt" w
    ${IfNot} ${Errors}
      FileWrite $0 $Refused
      FileClose $0
    ${EndIf}
    ClearErrors
    Pop $0
  ${EndIf}
FunctionEnd
; In a test it's the fake agent that comes back.
!ifdef TRY
  !define START '"$INSTDIR\savrion.exe" --fake'
!else
  !define START '"$INSTDIR\savrion.exe"'
!endif
Function Again
  ${If} $Restart = 1
  ${AndIf} ${FileExists} "$INSTDIR\savrion.exe"
    Exec '${START}$Tray'
  ${EndIf}
FunctionEnd
; Setup can discover a conflict before the updater even decides to quit.
; A tray restart during that interval sees the existing window and exits.
; Only wait for the window. A refused update must not stop an engine.
Function WaitForWindow
  StrCpy $2 0
  ${Do}
    StrCpy $Why ""
    !insertmacro TryLock "window.lock" $LockWindow "window"
    Call Release
    ${If} $Why == ""
    ${OrIf} $2 >= ${PATIENCE}
      Return
    ${EndIf}
    Sleep 1000
    IntOp $2 $2 + 1
  ${Loop}
FunctionEnd
; A refusal at the very start, with $Refused. The updater starts setup before its own window is gone, and a second Savrion
; ends at once while the first one is there.
Function GiveUp
  Call CheckDestination
  Call TellWhy
  ${If} $Restart = 1
    Call WaitForWindow
  ${EndIf}
  Call Again
FunctionEnd
!insertmacro Running ""
!insertmacro Running "un."

; ---- Setup ----

Page custom StartPage
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipFolder
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowFolder
!define MUI_DIRECTORYPAGE_TEXT_TOP "Savrion is installed here, only for you. The suggested folder is fine. If you choose another one, take one that only you can change. Your chats are kept in ${DATA}."
!insertmacro MUI_PAGE_DIRECTORY
; It counts only files of the section itself, and Unpack is a function: it said "Space required: 0.0 KB".
SpaceTexts none
Page custom WaitPage
!insertmacro MUI_PAGE_INSTFILES
Page custom DonePage DoneLeave

UninstPage custom un.AskPage un.AskLeave
UninstPage custom un.WaitPage
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

Function .onInit
  SetRegView 64
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/R" $1
  ${IfNot} ${Errors}
    StrCpy $Restart 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/TRAY" $1
  ${IfNot} ${Errors}
    StrCpy $Tray " --tray"
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${AtLeastBuild} 17763
    MessageBox MB_ICONSTOP "Savrion needs Windows 10 version 1809 or newer." /SD IDOK
    ${If} $Update = 1
      StrCpy $Refused "windows"
      Call GiveUp
    ${EndIf}
    SetErrorLevel 2
    Quit
  ${EndIf}

  ClearErrors
  GetDLLVersion "$INSTDIR\savrion.exe" $0 $1
  ${IfNot} ${Errors}
    IntOp $2 $0 >> 16
    IntOp $3 $0 & 0xFFFF
    IntOp $4 $1 >> 16
    IntOp $5 $1 & 0xFFFF
    StrCpy $Old "$2.$3.$4"
    ${VersionCompare} "$Old.$5" "${NUMBERS}" $0
    ${If} $0 = 1
      StrCpy $Older 1
    ${EndIf}
  ${EndIf}
  ; Only an interactive install may go back. Older versions can lack security fixes
  ; and may be unable to open the newer data format.
  ${If} $Older = 1
    ${If} ${Silent}
    ${OrIf} $Update = 1
      StrCpy $Refused "older"
      Call GiveUp
      SetErrorLevel 4
      Quit
    ${EndIf}
  ${EndIf}

  SetRegView 32
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${EndIf}
  SetRegView 64
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_YESNO|MB_ICONINFORMATION "Savrion draws its window with WebView2 from Microsoft, and this computer doesn't have it.$\r$\n$\r$\nOpen Microsoft's page to get it? Savrion can be installed first." /SD IDNO IDNO +2
    ExecShell open "https://developer.microsoft.com/microsoft-edge/webview2/consumer/"
  ${EndIf}
FunctionEnd

; Programs and chats in one folder would make uninstalling dangerous.
Function .onVerifyInstDir
  ${If} $INSTDIR == "${DATA}"
    Abort
  ${EndIf}
FunctionEnd

Function StartPage
  ${If} $Old == ""
  ${OrIf} $Update = 1
    Abort
  ${EndIf}
  ${If} $Older = 1
    !insertmacro MUI_HEADER_TEXT "Go back to Savrion ${VERSION}?" "You have the newer version $Old."
    StrCpy $0 "This older version may not open any of your chats. Setup leaves your data in place.$\r$\n$\r$\nBefore going back, quit Savrion and back up the entire Savrion data folder. If your chats won't open, reinstall the newer version ($Old)."
  ${Else}
    !insertmacro MUI_HEADER_TEXT "Update Savrion to ${VERSION}" "You have version $Old."
    StrCpy $0 "Your chats and tasks stay where they are. If an agent is working, setup waits for it."
  ${EndIf}
  nsDialogs::Create 1018
  Pop $1
  ${NSD_CreateLabel} 0 0 100% 100% $0
  Pop $Text
  nsDialogs::Show
FunctionEnd

Function SkipFolder
  ${If} $Old != ""
    Abort
  ${EndIf}
FunctionEnd

Function ShowFolder
  !insertmacro NoBack
FunctionEnd

!define NEW "$INSTDIR\.savrion-new"
!define OLD "$INSTDIR\.savrion-old"
; savrion.exe is the last: as long as the new one still lies in ${NEW}, the old version counts. Savrion itself looks at that too
; when it starts (apps/desktop/src/update/mend.rs, with the same names), so a power cut halfway ends well.
!macro Each how
  !insertmacro ${how} "savrion-engine.exe"
  !insertmacro ${how} "uninstall.exe"
  !insertmacro ${how} "LICENSE.txt"
  !insertmacro ${how} "third-party.txt"
  !insertmacro ${how} "savrion-dictation.exe"
  !insertmacro ${how} "savrion.exe"
!macroend

; Reject name collisions before even asking an existing engine to stop. Check silent /D installs too.
!macro CheckName file
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\${file}") i .r0 ?e'
  Pop $1
  ${If} $0 <> -1
    IntOp $1 $0 & 0x410 ; reparse point or directory
    ${If} $1 <> 0
      Goto conflict
    ${EndIf}
    ${If} $9 = 0
      ${If} $Retry = 0
      ${OrIf} ${FileExists} "${NEW}\${file}"
        Goto conflict
      ${EndIf}
      StrCpy $R0 "${file}"
      Call CheckMoved
      ${If} ${Errors}
        Goto conflict
      ${EndIf}
    ${EndIf}
    StrCpy $Accepted "$Accepted|${file}|"
  ${ElseIf} $1 <> 2
  ${AndIf} $1 <> 3
    Goto conflict
  ${EndIf}
!macroend
!macro CheckStage dir
  System::Call 'kernel32::GetFileAttributesW(w "${dir}") i .r0 ?e'
  Pop $1
  ${If} $0 = -1
    ${If} $1 <> 2
    ${AndIf} $1 <> 3
      Goto conflict
    ${EndIf}
  ${Else}
    IntOp $1 $0 & 0x410
    ${If} $1 <> 0x10
      Goto conflict
    ${EndIf}
    StrCpy $Retry 1
  ${EndIf}
!macroend
; NSIS may return an empty name for a folder that does not exist yet.
; Resolve those paths without creating either directory.
!macro ResolveFolder source reg
  GetFullPathName $${reg} "${source}"
  ${If} $${reg} == ""
    System::Call 'kernel32::GetFullPathNameW(w "${source}", i ${NSIS_MAX_STRLEN}, w .r${reg}, p 0) i .r4'
    ${If} $4 = 0
    ${OrIf} $4 >= ${NSIS_MAX_STRLEN}
    ${OrIf} $${reg} == ""
      Goto conflict
    ${EndIf}
  ${EndIf}
!macroend
Function CheckDestination
  StrCpy $StageCheck ""
  !insertmacro ResolveFolder "$INSTDIR" 0
  !insertmacro ResolveFolder "${DATA}" 1
  StrLen $2 "$1\"
  StrCpy $3 "$0\" $2
  ${If} $3 == "$1\"
    Goto conflict
  ${EndIf}
  StrCpy $Retry 0
  StrCpy $StageCheck "checking"
  !insertmacro CheckStage "${NEW}"
  !insertmacro CheckStage "${OLD}"
  ${If} $Retry = 1
    ; Check ownership before inspecting any files under either directory.
      StrCpy $9 1
      !insertmacro CheckName ".savrion-new\installing"
      ClearErrors
      FileOpen $0 "${NEW}\installing" r
      ${If} ${Errors}
        Goto conflict
      ${EndIf}
      FileSeek $0 0 END $2
      FileSeek $0 0 SET
      FileRead $0 $1
      FileClose $0
      ${If} $2 <> 13
        Goto conflict
      ${EndIf}
      StrCmpS $1 "Savrion setup" +2
      Goto conflict
  ${EndIf}
  StrCpy $StageCheck ""
  identify:
  ; A marker only identifies the staging folders. Establish ownership of the
  ; destination independently, even on a retry.
  StrCpy $9 0
  ; A previous setup may have stopped before moving the last executable into place.
  ${If} ${FileExists} "$INSTDIR\uninstall.exe"
  ${AndIf} ${FileExists} "$INSTDIR\savrion-engine.exe"
    ClearErrors
    GetDLLVersion "$INSTDIR\savrion.exe" $0 $1
    ${If} ${Errors}
    ${AndIf} $Retry = 1
      ClearErrors
      GetDLLVersion "${OLD}\savrion.exe" $0 $1
    ${EndIf}
    ${IfNot} ${Errors}
      ; A version number alone also matches unrelated programs. Our NSIS uninstaller
      ; carries this English Unicode product resource. Read it without running it.
      StrCpy $2 "$INSTDIR\uninstall.exe"
      System::Call 'version::GetFileVersionInfoSizeW(w r2, p 0) i .r3'
      ${If} $3 > 0
        System::Alloc $3
        Pop $4
        ${If} $4 <> 0
          System::Call 'version::GetFileVersionInfoW(w r2, i 0, i r3, p r4) i .r5'
          ${If} $5 <> 0
            System::Call 'version::VerQueryValueW(p r4, w "\StringFileInfo\040904b0\ProductName", *p .r6, *i .r7) i .r5'
            ${If} $5 <> 0
            ${AndIf} $7 = 8
              System::Call '*$6(&w8 .r8)'
              ${If} $8 == "Savrion"
                StrCpy $9 1
              ${EndIf}
            ${EndIf}
          ${EndIf}
          System::Free $4
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ${If} $9 = 0
  ${AndIf} $Retry = 1
    ; A first install has no originals to put back. Don't restore files over
    ; a destination we couldn't identify as a previous installation.
    FindFirst $0 $1 "${OLD}\*.*"
    ${DoWhile} $1 != ""
      ${If} $1 != "."
      ${AndIf} $1 != ".."
        FindClose $0
        Goto conflict
      ${EndIf}
      FindNext $0 $1
    ${Loop}
    FindClose $0
  ${EndIf}
  StrCpy $Accepted ""
  !insertmacro Each CheckName
  ${If} $StageCheck == "blocked"
    ${If} $9 = 1
    ${AndIf} ${FileExists} "$INSTDIR\LICENSE.txt"
    ${AndIf} ${FileExists} "$INSTDIR\third-party.txt"
      !insertmacro Tell "folder"
      Call Again
    ${EndIf}
    Goto conflict
  ${EndIf}
  Return
  conflict:
    Call Release
    ; A staging conflict alone may leave a complete install. Never run an
    ; unverified destination or one that might still need its backup.
    ${If} $StageCheck == "checking"
    ${AndIf} $Restart = 1
    ${AndIf} $Update = 1
      Call WaitForWindow
    ${Else}
      Goto refused
    ${EndIf}
    ${If} $Why == ""
      System::Call 'kernel32::GetFileAttributesW(w "${OLD}") i .r0 ?e'
      Pop $1
      ${If} $0 = -1
      ${AndIf} $1 = 2
        StrCpy $StageCheck "blocked"
        StrCpy $Retry 0
        Goto identify
      ${EndIf}
    ${EndIf}
    refused:
    !insertmacro Tell "folder"
    MessageBox MB_ICONSTOP "Savrion can't use this folder without risking other files. Run setup again and choose an empty private folder." /SD IDOK
    SetErrorLevel 6
    Quit
FunctionEnd

Function Unpack
  File "${FILES}\savrion.exe"
  !ifdef TRY
    ReadEnvStr $0 "SAVRION_TEST_ABORT_UNPACK"
    ${If} $0 == "1"
      Abort
    ${EndIf}
    ClearErrors
  !endif
  File "${FILES}\savrion-engine.exe"
  File "${FILES}\savrion-dictation.exe"
  File "${FILES}\LICENSE.txt"
  File "${FILES}\third-party.txt"
  WriteUninstaller "$OUTDIR\uninstall.exe"
FunctionEnd

; A first install interrupted during the swap can already have moved files.
; Compare each with this very installer, without running anything in the destination.
Function CheckMoved
  ClearErrors
  ${IfNot} ${FileExists} "${NEW}\savrion.exe"
    SetErrors
    Return
  ${EndIf}
  InitPluginsDir
  ${IfNot} ${FileExists} "$PLUGINSDIR\payload\savrion.exe"
    SetOutPath "$PLUGINSDIR\payload"
    ${If} ${Errors}
      SetErrors
      Return
    ${EndIf}
    Call Unpack
    ${If} ${Errors}
      SetErrors
      Return
    ${EndIf}
  ${EndIf}
  FileOpen $0 "$PLUGINSDIR\payload\$R0" r
  ${If} ${Errors}
    SetErrors
    Return
  ${EndIf}
  FileOpen $1 "$INSTDIR\$R0" r
  ${If} ${Errors}
    FileClose $0
    SetErrors
    Return
  ${EndIf}
  System::Alloc 65536
  Pop $2
  System::Alloc 65536
  Pop $3
  StrCpy $7 0
  ${DoWhile} $2 <> 0
    ${If} $3 = 0
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::ReadFile(p r0, p r2, i 65536, *i .r4, p 0) i .r6'
    ${If} $6 = 0
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::ReadFile(p r1, p r3, i 65536, *i .r5, p 0) i .r6'
    ${If} $6 = 0
    ${OrIf} $4 <> $5
      ${ExitDo}
    ${EndIf}
    ${If} $4 = 0
      StrCpy $7 1
      ${ExitDo}
    ${EndIf}
    System::Call 'msvcrt::memcmp(p r2, p r3, i r4) i .r6 ?c'
    ${If} $6 <> 0
      ${ExitDo}
    ${EndIf}
  ${Loop}
  System::Free $2
  System::Free $3
  FileClose $0
  FileClose $1
  ${If} $7 = 0
    SetErrors
  ${EndIf}
FunctionEnd
; Asking for ${Errors} also clears it, so a failure is kept in $Failed.
!macro Failure
  ${If} ${Errors}
    StrCpy $Failed 1
  ${EndIf}
!macroend
; In one go in place of what is there: at no moment is the file gone. A virus scanner can have it open for a moment.
!macro Move from to flags
  StrCpy $1 0
  ${Do}
    System::Call 'kernel32::MoveFileExW(w "${from}", w "${to}", i ${flags}) i .r0'
    IntOp $1 $1 + 1
    ${If} $0 <> 0
    ${OrIf} $1 > 20
      ${ExitDo}
    ${EndIf}
    Sleep 100
  ${Loop}
  ${If} $0 = 0
    StrCpy $Failed 1
  ${EndIf}
!macroend
; A second name for the old file costs nothing. Not every kind of disk can do that, and then it's a copy, which only gets its
; name when it's whole.
!macro Keep file
  ${StrStr} $0 "$Accepted" "|${file}|"
  ${If} $Failed = 0
  ${AndIf} $0 != ""
  ${AndIf} ${FileExists} "$INSTDIR\${file}"
    !ifdef TRY
      ReadEnvStr $0 "SAVRION_TEST_COPY_BACKUP"
      ${If} $0 == "1"
        StrCpy $0 0
      ${Else}
    !endif
    System::Call 'kernel32::CreateHardLinkW(w "${OLD}\${file}", w "$INSTDIR\${file}", p 0) i .r0'
    !ifdef TRY
      ${EndIf}
    !endif
    ${If} $0 = 0
      System::Call 'kernel32::CopyFileW(w "$INSTDIR\${file}", w "${OLD}\copy", i 1) i .r0'
      ${If} $0 = 0
        StrCpy $Failed 1
      ${Else}
        !insertmacro Move "${OLD}\copy" "${OLD}\${file}" 9
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
!macro Swap file
  ${If} $Failed = 0
    ${If} ${FileExists} "${OLD}\${file}"
      !insertmacro Move "${NEW}\${file}" "$INSTDIR\${file}" 9
    ${Else}
      ; WRITE_THROUGH without REPLACE_EXISTING. A file that arrived meanwhile belongs to someone else.
      !insertmacro Move "${NEW}\${file}" "$INSTDIR\${file}" 8
      ${If} $Failed = 1
        StrCpy $Restart 0
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
; What had no old one goes away.
!macro PutBack file
  ${IfNot} ${FileExists} "${NEW}\${file}"
    ${If} ${FileExists} "${OLD}\${file}"
      !insertmacro Move "${OLD}\${file}" "$INSTDIR\${file}" 9
    ${Else}
      ClearErrors
      Delete "$INSTDIR\${file}"
      !insertmacro Failure
    ${EndIf}
  ${EndIf}
!macroend
; After a setup that was cut off, nobody knows what had no old one.
!macro Mend file
  ${IfNot} ${FileExists} "${NEW}\${file}"
  ${AndIf} ${FileExists} "${OLD}\${file}"
    !insertmacro Move "${OLD}\${file}" "$INSTDIR\${file}" 9
  ${EndIf}
!macroend
; On a first install, CheckMoved verified these files byte for byte. Return them
; to their empty staging slots before removing the marker. Another interruption
; then leaves the same recoverable layout, with no previous version to back up.
!macro ReturnMoved file
  ${StrStr} $0 "$Accepted" "|${file}|"
  ${If} $0 != ""
    !insertmacro Move "$INSTDIR\${file}" "${NEW}\${file}" 8
    Call CheckRestored
  ${EndIf}
!macroend
!macro CleanOld file
  Delete "${OLD}\${file}"
!macroend
!macro CleanNew file
  Delete "${NEW}\${file}"
!macroend
; First the old ones: without those there is nothing to put back.
!macro CleanAll
  !insertmacro Each CleanOld
  Delete "${OLD}\copy"
  RMDir "${OLD}"
  System::Call 'kernel32::GetFileAttributesW(w "${OLD}") i .r0 ?e'
  Pop $1
  ${If} $0 = -1
  ${AndIf} $1 = 2
    ClearErrors
    !insertmacro Each CleanNew
    ${IfNot} ${Errors}
      Delete "${NEW}\installing"
      RMDir "${NEW}"
    ${EndIf}
  ${EndIf}
!macroend

; A failed restore still needs both folders, and the window must not start with the wrong engine.
Function CheckRestored
  ${If} $Failed = 1
    Call Release
    !insertmacro Tell "files"
    MessageBox MB_ICONSTOP "Savrion couldn't finish putting the previous version back. Close programs using its files and run setup again. Keep both recovery folders until then." /SD IDOK
    SetErrorLevel 5
    Quit
  ${EndIf}
FunctionEnd

Function StagingFailed
  Call Release
  !insertmacro Tell "files"
  ${If} $Staging = 1
    StrCpy $Staging 0
    Call Again
  ${EndIf}
  SetErrorLevel 5
FunctionEnd

Function .onInstFailed
  ${If} $Staging = 1
    Call StagingFailed
  ${EndIf}
FunctionEnd

Function CheckStaging
  ${If} $Failed = 1
    Call StagingFailed
    MessageBox MB_ICONSTOP "Savrion couldn't prepare the new files. Check the free space and close programs using the setup folder." /SD IDOK
    Quit
  ${EndIf}
FunctionEnd

Section
  ${If} ${Silent}
    Call CheckDestination
    Call WaitSilently
  ${EndIf}

  ; A setup that was cut off halfway.
  Call CheckDestination
  StrCpy $Failed 0
  ${If} $9 = 0
  ${AndIf} $Accepted != ""
    !insertmacro Each ReturnMoved
    StrCpy $Accepted ""
  ${ElseIf} ${FileExists} "${NEW}\savrion.exe"
    !insertmacro Each Mend
    Call CheckRestored
  ${EndIf}
  !insertmacro CleanAll
  ; CheckDestination leaves $9 set only for a recognized installation.
  StrCpy $Staging $9
  ; A locked staging file must not be mistaken for part of a new attempt.
  ${If} ${FileExists} "${OLD}\*.*"
  ${OrIf} ${FileExists} "${NEW}\*.*"
    StrCpy $Failed 1
    Call CheckStaging
  ${EndIf}

  ; First everything next to the old programs, then change them in one go. If that fails, the old version is put back.
  ClearErrors
  SetOutPath "${NEW}"
  !insertmacro Failure
  Call CheckStaging
  FileOpen $0 "${NEW}\installing" w
  !insertmacro Failure
  Call CheckStaging
  FileWrite $0 "Savrion setup"
  FileClose $0
  !insertmacro Failure
  Call CheckStaging
  Call Unpack
  !insertmacro Failure
  Call CheckStaging
  SetOutPath "$INSTDIR"
  CreateDirectory "${OLD}"
  !insertmacro Failure
  !ifdef TRY
    ; Reproduce a file arriving between the final check and the swap, without a timing race.
    System::Call 'kernel32::CopyFileW(w "${TRYDATA}\arriving-unpacked", w "$INSTDIR\LICENSE.txt", i 1) i .r0'
  !endif
  !insertmacro Each Keep
  !ifdef TRY
    ; Simulate interruption after backups, before the first move.
    ${If} ${FileExists} "${TRYDATA}\cut-before-swap"
      SetErrorLevel 88
      Quit
    ${EndIf}
    System::Call 'kernel32::CopyFileW(w "${TRYDATA}\arriving-backed-up", w "$INSTDIR\LICENSE.txt", i 1) i .r0'
  !endif
  StrCpy $Staging 0
  ${If} $Failed = 0
    !insertmacro Each Swap
    ${If} $Failed = 1
      StrCpy $Failed 0
      !insertmacro Each PutBack
      Call CheckRestored
      StrCpy $Failed 1
    ${EndIf}
  ${EndIf}
  !insertmacro CleanAll
  ${If} $Failed = 1
    Call Release
    !insertmacro Tell "files"
    Call Again
    SetErrorLevel 5
    MessageBox MB_ICONSTOP "The files couldn't be written to $INSTDIR. The disk may be full, or a virus scanner holds them.$\r$\n$\r$\nThe version you had is still there." /SD IDOK
    Quit
  ${EndIf}

  !ifndef TRY
    CreateShortcut "$SMPROGRAMS\Savrion.lnk" "$INSTDIR\savrion.exe"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Savrion"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\savrion.exe"
    WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Savrion"
    WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K /G=0" $0 $1 $2
    WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0
  !endif
  Call Release
SectionEnd

Function .onInstSuccess
  Call Again
FunctionEnd

Function DonePage
  ${If} $Update = 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Savrion ${VERSION} is ready" ""
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateCheckbox} 0 0 100% 12u "Start Savrion"
  Pop $Box
  ${NSD_Check} $Box
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:Finish"
  nsDialogs::Show
FunctionEnd

Function DoneLeave
  ${NSD_GetState} $Box $0
  ${If} $0 = ${BST_CHECKED}
    Exec '${START}'
  ${EndIf}
FunctionEnd

; ---- Uninstall ----

Function un.onInit
  SetAutoClose false
  SetRegView 64
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/DELETECHATS" $1
  ${IfNot} ${Errors}
    StrCpy $DeleteData 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/DELETEHELD" $1
  ${IfNot} ${Errors}
    StrCpy $DeleteHeld 1
  ${EndIf}
FunctionEnd

; What Savrion moved aside before an agent could delete it. The engine knows how much, also on another drive. If it doesn't
; answer, the list itself tells that there is something.
Function un.CountHeld
  StrCpy $Held ""
  ${If} ${FileExists} "${DATA}\aside\list\*.json"
    StrCpy $Held "nobody could tell how much"
    ${If} ${FileExists} "$INSTDIR\savrion-engine.exe"
      !insertmacro Data
      nsExec::ExecToStack /TIMEOUT=20000 '"$INSTDIR\savrion-engine.exe" --held'
      !insertmacro DataBack
      Pop $0
      Pop $1
      ${If} $0 == 0
        StrCpy $Held $1
      ${EndIf}
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.AskPage
  ${If} $Held == ""
    Call un.CountHeld
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Remove Savrion" "Your own projects stay as they are."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 36u "Your chats and tasks stay on this computer, in ${DATA}$\r$\n$\r$\nIf you install Savrion again, they are back."
  Pop $Text
  ${NSD_CreateCheckbox} 0 44u 100% 12u "Delete my chats and tasks too"
  Pop $Box
  ${NSD_CreateLabel} 12u 58u 95% 26u "This can't be undone. It also deletes work of agents that you haven't merged into your project yet, and the steps you could go back to."
  Pop $Text
  StrCpy $HeldBox 0
  ${If} $Held != ""
    ${NSD_OnClick} $Box un.AskClick
    ${NSD_CreateCheckbox} 12u 88u 95% 12u "Also delete what Savrion kept after a delete: $Held"
    Pop $HeldBox
    EnableWindow $HeldBox 0
    ${NSD_CreateLabel} 24u 102u 91% 38u "Agents were about to delete these files of yours, and there is no other copy. Without this tick they stay in ${DATA}\aside, or in a folder .savrion-aside on the drive they were on."
    Pop $Text
  ${EndIf}
  nsDialogs::Show
FunctionEnd

; The second box only means something with the first.
Function un.AskClick
  Pop $0
  ${NSD_GetState} $Box $0
  ${If} $0 = ${BST_CHECKED}
    EnableWindow $HeldBox 1
  ${Else}
    ${NSD_Uncheck} $HeldBox
    EnableWindow $HeldBox 0
  ${EndIf}
FunctionEnd

Function un.AskLeave
  ${NSD_GetState} $Box $0
  StrCpy $DeleteData 0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $DeleteData 1
  ${EndIf}
  StrCpy $DeleteHeld 0
  ${If} $HeldBox <> 0
    ${NSD_GetState} $HeldBox $0
    ${If} $0 = ${BST_CHECKED}
      StrCpy $DeleteHeld 1
    ${EndIf}
  ${EndIf}
FunctionEnd

; Never `RMDir /r`: it walks through links, and a task's copy can hold a link to the user's own project. In a test it
; deleted the files behind such a link. Windows' own `rd` removes only the link. \\?\ is for very long paths.
; Everything in the folder but `aside`: $2 is how often it was tried, and $3 becomes 1 when something is still there.
Function un.DeleteMost
  StrCpy $3 0
  FindFirst $4 $5 "${DATA}\*.*"
  ${DoWhile} $5 != ""
    ${If} $5 != "."
    ${AndIf} $5 != ".."
    ${AndIf} $5 != "aside"
      ${If} ${FileExists} "${DATA}\$5\*.*"
        nsExec::Exec '"$SYSDIR\cmd.exe" /d /c rd /s /q "\\?\${DATA}\$5"'
        Pop $0
      ${Else}
        SetFileAttributes "${DATA}\$5" NORMAL
        Delete "${DATA}\$5"
      ${EndIf}
      ${If} ${FileExists} "${DATA}\$5"
        StrCpy $3 1
      ${EndIf}
    ${EndIf}
    FindNext $4 $5
  ${Loop}
  FindClose $4
FunctionEnd

!macro Remove file
  Delete "$INSTDIR\${file}"
!macroend

Section Uninstall
  ${If} ${Silent}
    Call un.WaitSilently
  ${EndIf}
  ; Only the engine finds all of it, so this comes while the engine is still there. What it can't delete stays, with its list.
  StrCpy $Left ""
  ${If} $DeleteData = 1
  ${AndIf} $DeleteHeld = 1
  ${AndIf} ${FileExists} "${DATA}\aside\list\*.json"
    !insertmacro Data
    nsExec::ExecToStack '"$INSTDIR\savrion-engine.exe" --held-delete'
    !insertmacro DataBack
    Pop $0
    Pop $1
    ${If} $0 != 0
      StrCpy $Left "${DATA}\aside"
    ${EndIf}
  ${EndIf}
  ; Savrion doesn't start with Windows anymore. Only the program itself knows where that stands.
  ${If} ${FileExists} "$INSTDIR\savrion.exe"
    ; Either inherited override sends startup cleanup to a test file instead of the Run entry.
    ; This is the last Savrion helper. Only the test uninstaller supplies its own isolated data.
    System::Call 'kernel32::SetEnvironmentVariable(t "SAVRION_POS", p 0)'
    System::Call 'kernel32::SetEnvironmentVariable(t "SAVRION_DATA", p 0)'
    !ifdef TRY
      !insertmacro Data
    !endif
    nsExec::Exec /TIMEOUT=20000 '"$INSTDIR\savrion.exe" --uninstall'
    Pop $0
  ${EndIf}
  ; By name, because the user may have chosen a folder with other things in it.
  !insertmacro Each Remove
  ; Leave any recovery folders alone. They can contain the only backup from an
  ; interrupted setup, or be links to another project.
  ; A new version that was fetched and not installed yet.
  ${If} ${FileExists} "${DATA}\update\*.*"
    nsExec::Exec '"$SYSDIR\cmd.exe" /d /c rd /s /q "\\?\${DATA}\update"'
    Pop $0
  ${EndIf}
  ; What was fetched to write down speech, hundreds of megabytes. It's nobody's own work, and Savrion can fetch it again.
  ${If} ${FileExists} "${DATA}\dictation\*.*"
    nsExec::Exec '"$SYSDIR\cmd.exe" /d /c rd /s /q "\\?\${DATA}\dictation"'
    Pop $0
  ${EndIf}
  SetOutPath "$TEMP"
  RMDir "$INSTDIR"
  !ifndef TRY
    Delete "$SMPROGRAMS\Savrion.lnk"
    DeleteRegKey HKCU "${UNINSTALL}"
    ; The name and icon of Savrion's notifications. The window writes it.
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\dev.savrion.desktop"
  !endif
  ; Nothing can start anymore, so the locks can go. They would keep the folder there.
  Call un.Release

  ${If} $DeleteData = 1
    ; WebView2 may need a moment to let go of its files.
    StrCpy $2 0
    ${Do}
      Call un.DeleteMost
      IntOp $2 $2 + 1
      ${If} $3 = 0
        ${ExitDo}
      ${EndIf}
      ${If} $2 > 5
        MessageBox MB_ICONEXCLAMATION "Not everything could be deleted. You can delete what is left yourself, but the folder aside in it has files that an agent was about to delete:$\r$\n${DATA}" /SD IDOK
        ${ExitDo}
      ${EndIf}
      Sleep 1000
    ${Loop}
    ; These only go when they are empty.
    RMDir "${DATA}\aside\list"
    RMDir "${DATA}\aside"
    RMDir "${DATA}"
    ${If} $Left != ""
      MessageBox MB_ICONEXCLAMATION "Some of what Savrion kept after a delete is still there, because another program has it open:$\r$\n$Left" /SD IDOK
    ${EndIf}
  ${EndIf}
SectionEnd

; ==============================================================================
; AURALIS — INSTALADOR UNIVERSAL INTELIGENTE WINDOWS (x64 + ARM64 NATIVO)
; Autodetecção Win32 (IsWow64Process2 + fallback WOW64) + /UPDATE /AUTO_RESTART
; Mesmo padrão de upgrade silencioso sem janela CMD do Arduino Turbo IDE
; ==============================================================================

Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define APP_NAME "Auralis"
!define APP_PUBLISHER "ArthurA32"
!define APP_WEBSITE "https://github.com/ArthurA32/auralis"
!ifndef APP_VERSION
  !define APP_VERSION "1.4.0"
!endif
!ifndef OUTPUT_FILE
  !define OUTPUT_FILE "..\dist\Auralis_Setup_Universal.exe"
!endif
!ifndef BIN_X64
  !define BIN_X64 "..\dist\Auralis_x64.exe"
!endif
!ifndef BIN_ARM64
  !define BIN_ARM64 "..\dist\Auralis_ARM64.exe"
!endif
!define APP_EXE "Auralis.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Auralis"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} Universal Installer (x64 + ARM64)"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"

Name "${APP_NAME} ${APP_VERSION} (Universal x64/ARM64)"
OutFile "${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\Auralis"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"

Var AutoRestart
Var IsUpdating
Var NoLaunch
Var TargetArch
Var TargetArchLabel

!define MUI_ICON "..\crates\jbl-desktop\icons\icon.ico"
!define MUI_UNICON "..\crates\jbl-desktop\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_CUSTOMFUNCTION_GUIINIT CustomGUIInit

; 1. Boas-vindas (pulada em /UPDATE)
!define MUI_PAGE_CUSTOMFUNCTION_PRE WelcomePre
!define MUI_WELCOMEPAGE_TITLE "Bem-vindo ao Instalador Universal do ${APP_NAME}"
!define MUI_WELCOMEPAGE_TEXT "O ${APP_NAME} oferece controle Bluetooth LE nativo em Rust para 25 caixas JBL (PartyBoost, Auracast, Equalizador), motor WASAPI Audio Sync multi-saída e monitor ultraleve de bateria na bandeja do Windows.$\r$\n$\r$\nArquitetura detectada automaticamente: $TargetArchLabel$\r$\n$\r$\nClique em Avançar para continuar."
!insertmacro MUI_PAGE_WELCOME

; 2. Pasta de instalação (pulada em /UPDATE)
!define MUI_PAGE_CUSTOMFUNCTION_PRE DirectoryPre
!insertmacro MUI_PAGE_DIRECTORY

; 3. Componentes opcionais (pulada em /UPDATE)
!define MUI_PAGE_CUSTOMFUNCTION_PRE ComponentsPre
!insertmacro MUI_PAGE_COMPONENTS

; 4. Progresso da instalação / atualização
!define MUI_PAGE_CUSTOMFUNCTION_PRE InstFilesPre
!insertmacro MUI_PAGE_INSTFILES

; 5. Conclusão (pulada em /UPDATE)
!define MUI_PAGE_CUSTOMFUNCTION_PRE FinishPre
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o ${APP_NAME} agora"
!insertmacro MUI_PAGE_FINISH

; Desinstalador
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "PortugueseBR"

; ==============================================================================
; AUTODETECÇÃO NATIVA DE ARQUITETURA (x64 vs ARM64)
; ==============================================================================

Function DetectCpuArch
  StrCpy $TargetArch "x64"
  StrCpy $TargetArchLabel "Windows x64 Nativo (Intel/AMD)"

  ; Camada 1 (Win32 oficial): kernel32::IsWow64Process2(hProcess, *USHORT ProcessMachine, *USHORT NativeMachine)
  ; IMAGE_FILE_MACHINE_ARM64 = 0xAA64 (43620) | IMAGE_FILE_MACHINE_AMD64 = 0x8664 (34404)
  System::Call 'kernel32::GetCurrentProcess() p .r0'
  System::Call 'kernel32::IsWow64Process2(p r0, *i 0 .r1, *i 0 .r2) i .r3'
  ${If} $3 != 0
    IntOp $2 $2 & 0xFFFF
    ${If} $2 == 43620
      StrCpy $TargetArch "ARM64"
      StrCpy $TargetArchLabel "Windows ARM64 Nativo (Snapdragon / ARM)"
      Return
    ${ElseIf} $2 == 34404
      StrCpy $TargetArch "x64"
      StrCpy $TargetArchLabel "Windows x64 Nativo (Intel/AMD)"
      Return
    ${EndIf}
  ${EndIf}

  ; Camada 2 (Fallback via variáveis de ambiente WOW64)
  ReadEnvStr $0 "PROCESSOR_ARCHITEW6432"
  ${If} $0 == "ARM64"
    StrCpy $TargetArch "ARM64"
    StrCpy $TargetArchLabel "Windows ARM64 Nativo (Snapdragon / ARM)"
    Return
  ${EndIf}
  ReadEnvStr $0 "PROCESSOR_ARCHITECTURE"
  ${If} $0 == "ARM64"
    StrCpy $TargetArch "ARM64"
    StrCpy $TargetArchLabel "Windows ARM64 Nativo (Snapdragon / ARM)"
  ${EndIf}
FunctionEnd

; ==============================================================================
; INICIALIZAÇÃO & DETECÇÃO DE /UPDATE /AUTO_RESTART (PADRÃO TURBO IDE)
; ==============================================================================

Function .onInit
  Call DetectCpuArch

  StrCpy $IsUpdating "0"
  StrCpy $AutoRestart "0"
  StrCpy $NoLaunch "0"

  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/NO_LAUNCH" $R1
  ${IfNot} ${Errors}
    StrCpy $NoLaunch "1"
  ${EndIf}

  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/AUTO_RESTART" $R1
  ${IfNot} ${Errors}
    StrCpy $AutoRestart "1"
  ${EndIf}

  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $IsUpdating "1"
    StrCpy $AutoRestart "1"
  ${EndIf}
FunctionEnd

Function CustomGUIInit
  ${If} $IsUpdating == "1"
    SendMessage $HWNDPARENT 0x000C 0 "STR:Atualizando ${APP_NAME} ($TargetArch) para v${APP_VERSION}"
  ${EndIf}
FunctionEnd

Function WelcomePre
  ${If} $IsUpdating == "1"
    Abort
  ${EndIf}
FunctionEnd

Function DirectoryPre
  ${If} $IsUpdating == "1"
    Abort
  ${EndIf}
FunctionEnd

Function ComponentsPre
  ${If} $IsUpdating == "1"
    Abort
  ${EndIf}
FunctionEnd

Function InstFilesPre
  ${If} $IsUpdating == "1"
    SendMessage $HWNDPARENT 0x000C 0 "STR:Atualizando ${APP_NAME} ($TargetArch)"
    !insertmacro MUI_HEADER_TEXT "Atualizando ${APP_NAME} para v${APP_VERSION}" "Instalando binário nativo $TargetArchLabel..."
    SetAutoClose true
  ${EndIf}
FunctionEnd

Function FinishPre
  ${If} $IsUpdating == "1"
    Abort
  ${EndIf}
FunctionEnd

; ==============================================================================
; SEÇÕES DE INSTALAÇÃO
; ==============================================================================

Section "Auralis (Obrigatório)" SecCore
  SectionIn RO

  ; Encerra instâncias abertas silenciosamente (zero janela preta de CMD)
  DetailPrint "Fechando instâncias ativas do ${APP_NAME}..."
  nsExec::Exec 'taskkill /F /IM "${APP_EXE}"'
  Sleep 800

  SetOutPath "$INSTDIR"
  DetailPrint "Arquitetura detectada: $TargetArchLabel"
  ${If} $IsUpdating == "1"
    DetailPrint "Atualizando ${APP_NAME} ($TargetArch) para v${APP_VERSION}..."
  ${Else}
    DetailPrint "Instalando ${APP_NAME} v${APP_VERSION} ($TargetArch)..."
  ${EndIf}

  ${If} $TargetArch == "ARM64"
    File "/oname=${APP_EXE}" "${BIN_ARM64}"
  ${Else}
    File "/oname=${APP_EXE}" "${BIN_X64}"
  ${EndIf}

  ; Atalho no Menu Iniciar
  CreateDirectory "$SMPROGRAMS\Auralis"
  CreateShortcut "$SMPROGRAMS\Auralis\Auralis.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\Auralis\Desinstalar Auralis.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0

  ; Desinstalador + registro atualizado em Aplicativos Instalados do Windows
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME} — Controle Acústico Bluetooth ($TargetArch)"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Architecture" "$TargetArch"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_WEBSITE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ; Se for atualização (/UPDATE /AUTO_RESTART) ou silencioso (/S), reabre o app atualizado (exceto se /NO_LAUNCH)
  ${If} $NoLaunch != "1"
    ${If} $AutoRestart == "1"
      DetailPrint "Reiniciando ${APP_NAME} v${APP_VERSION} ($TargetArch)..."
      Sleep 600
      Exec '"$INSTDIR\${APP_EXE}" --after-update'
    ${Else}
      IfSilent do_silent_restart skip_silent_restart
      do_silent_restart:
        Sleep 600
        Exec '"$INSTDIR\${APP_EXE}" --after-update'
      skip_silent_restart:
    ${EndIf}
  ${EndIf}
SectionEnd

Section "Atalho na Área de Trabalho" SecDesktop
  ${If} $IsUpdating != "1"
    CreateShortcut "$DESKTOP\Auralis.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  ${EndIf}
SectionEnd

Section "Iniciar automaticamente com o Windows (bandeja em segundo plano)" SecAutoStart
  ${If} $IsUpdating != "1"
    WriteRegStr HKCU "${RUN_KEY}" "${APP_NAME}" '"$INSTDIR\${APP_EXE}" --minimized'
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Instala automaticamente a versão nativa do Auralis ($TargetArchLabel) e o monitor ultraleve de bateria Bluetooth."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Cria um atalho do Auralis na sua Área de Trabalho."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutoStart} "Inicia o Auralis silenciosamente na bandeja do Windows (~6 MB de RAM) para monitorar baterias e avisar quando estiverem baixas."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM "${APP_EXE}" /T'
  Sleep 500

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${APP_EXE}.old"
  Delete "$INSTDIR\${APP_EXE}.new"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\Auralis.lnk"
  Delete "$SMPROGRAMS\Auralis\Auralis.lnk"
  Delete "$SMPROGRAMS\Auralis\Desinstalar Auralis.lnk"
  RMDir "$SMPROGRAMS\Auralis"

  DeleteRegValue HKCU "${RUN_KEY}" "${APP_NAME}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; ==============================================================================
; AURALIS — INSTALADOR OFICIAL WINDOWS x64 (COM MODO /UPDATE /AUTO_RESTART)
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
  !define APP_VERSION "1.1.6"
!endif
!ifndef OUTPUT_FILE
  !define OUTPUT_FILE "..\dist\Auralis_Setup_x64.exe"
!endif
!define APP_EXE "Auralis.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Auralis"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} Installer"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\Auralis"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"

Var AutoRestart
Var IsUpdating

!define MUI_ICON "..\crates\jbl-desktop\icons\icon.ico"
!define MUI_UNICON "..\crates\jbl-desktop\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_CUSTOMFUNCTION_GUIINIT CustomGUIInit

; 1. Boas-vindas (pulada em /UPDATE)
!define MUI_PAGE_CUSTOMFUNCTION_PRE WelcomePre
!define MUI_WELCOMEPAGE_TITLE "Bem-vindo ao Instalador do ${APP_NAME}"
!define MUI_WELCOMEPAGE_TEXT "O ${APP_NAME} oferece controle Bluetooth LE nativo em Rust para suas caixas de som (PartyBoost, Auracast, Equalizador) e monitoramento ultraleve de bateria na bandeja do Windows.$\r$\n$\r$\nClique em Avançar para continuar."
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
; INICIALIZAÇÃO & DETECÇÃO DE /UPDATE /AUTO_RESTART (PADRÃO TURBO IDE)
; ==============================================================================

Function .onInit
  StrCpy $IsUpdating "0"
  StrCpy $AutoRestart "0"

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
    SendMessage $HWNDPARENT 0x000C 0 "STR:Atualizando ${APP_NAME} para v${APP_VERSION}"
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
    SendMessage $HWNDPARENT 0x000C 0 "STR:Atualizando ${APP_NAME}"
    !insertmacro MUI_HEADER_TEXT "Atualizando ${APP_NAME} para v${APP_VERSION}" "Aguarde enquanto os arquivos estão sendo atualizados..."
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
  ${If} $IsUpdating == "1"
    DetailPrint "Atualizando ${APP_NAME} para v${APP_VERSION}..."
  ${Else}
    DetailPrint "Instalando ${APP_NAME} v${APP_VERSION}..."
  ${EndIf}

  File "..\dist\Auralis.exe"

  ; Atalho no Menu Iniciar
  CreateDirectory "$SMPROGRAMS\Auralis"
  CreateShortcut "$SMPROGRAMS\Auralis\Auralis.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\Auralis\Desinstalar Auralis.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0

  ; Desinstalador + registro atualizado em Aplicativos Instalados do Windows
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME} — Controle Acústico Bluetooth"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_WEBSITE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ; Se for atualização (/UPDATE /AUTO_RESTART) ou silencioso (/S), reabre o app atualizado!
  ${If} $AutoRestart == "1"
    DetailPrint "Reiniciando ${APP_NAME} v${APP_VERSION}..."
    Sleep 600
    Exec '"$INSTDIR\${APP_EXE}" --after-update'
  ${Else}
    IfSilent do_silent_restart skip_silent_restart
    do_silent_restart:
      Sleep 600
      Exec '"$INSTDIR\${APP_EXE}" --after-update'
    skip_silent_restart:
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
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Instala o aplicativo Auralis e o monitor ultraleve de bateria Bluetooth."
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

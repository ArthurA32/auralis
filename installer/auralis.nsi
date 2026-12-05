; Instalador Oficial do Auralis (Windows x64) — NSIS 3 + MUI2
; Instala em %LOCALAPPDATA%\Auralis (sem UAC/Admin, 100% compatível com o Auto-Updater em 1 clique!)
; Encerramento silencioso sem janela preta de CMD via nsExec::Exec.

Unicode True
!include "MUI2.nsh"

!define APP_NAME "Auralis"
!define APP_PUBLISHER "ArthurA32"
!ifndef APP_VERSION
  !define APP_VERSION "1.1.0"
!endif
!define APP_EXE "Auralis.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Auralis"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\Auralis_Setup_v${APP_VERSION}_x64.exe"
InstallDir "$LOCALAPPDATA\Auralis"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\crates\jbl-desktop\icons\icon.ico"
!define MUI_UNICON "..\crates\jbl-desktop\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o Auralis agora"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "PortugueseBR"

Section "Auralis (Obrigatório)" SecCore
  SectionIn RO

  ; Fecha qualquer instância em execução de forma 100% silenciosa (zero janela CMD)
  nsExec::Exec 'taskkill /F /IM "${APP_EXE}"'
  Sleep 350

  SetOutPath "$INSTDIR"
  File "..\dist\Auralis.exe"

  ; Atalho no Menu Iniciar
  CreateDirectory "$SMPROGRAMS\Auralis"
  CreateShortcut "$SMPROGRAMS\Auralis\Auralis.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

  ; Desinstalador + registro em Aplicativos Instalados do Windows
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME} — Controle Acústico Bluetooth"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Atalho na Área de Trabalho" SecDesktop
  CreateShortcut "$DESKTOP\Auralis.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

Section "Iniciar automaticamente com o Windows (bandeja em segundo plano)" SecAutoStart
  WriteRegStr HKCU "${RUN_KEY}" "${APP_NAME}" '"$INSTDIR\${APP_EXE}" --minimized'
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Instala o aplicativo Auralis e o monitor ultraleve de bateria Bluetooth."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Cria um atalho do Auralis na sua Área de Trabalho."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutoStart} "Inicia o Auralis silenciosamente na bandeja do Windows (~6 MB de RAM) para monitorar baterias e avisar quando estiverem baixas."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM "${APP_EXE}"'
  Sleep 350

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${APP_EXE}.old"
  Delete "$INSTDIR\${APP_EXE}.new"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\Auralis.lnk"
  Delete "$SMPROGRAMS\Auralis\Auralis.lnk"
  RMDir "$SMPROGRAMS\Auralis"

  DeleteRegValue HKCU "${RUN_KEY}" "${APP_NAME}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; Ganchos do instalador NSIS (Tauri). Texto simples, sem nada que o usuário digite.

; O app é instalado só dentro de Program Files (vale também para /D=).
!macro NSIS_HOOK_PREINSTALL
  GetFullPathName $0 "$INSTDIR"
  StrLen $1 "$PROGRAMFILES64\"
  StrCpy $2 "$0" $1
  ${If} $2 != "$PROGRAMFILES64\"
    MessageBox MB_ICONSTOP "O Organizador s${U+00F3} pode ser instalado dentro de Program Files." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
!macroend

; Antes de apagar os arquivos: o app tira o aviso semanal (tarefa do Agendador
; e chaves do usuário) e sai. Roda como usuário comum, nunca como administrador.
; Em atualização ($UpdateMode = 1) o aviso fica como está.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    nsis_tauri_utils::RunAsUser "$INSTDIR\organizador.exe" "--remover-aviso"
    Pop $0
    ${If} $0 = 0
      ; RunAsUser não espera: aguarda o processo sair (até 20 s).
      StrCpy $2 0
      ${DoWhile} $2 < 40
        Sleep 500
        nsis_tauri_utils::FindProcess "organizador.exe"
        Pop $1
        ${If} $1 <> 0
          ${ExitDo}
        ${EndIf}
        IntOp $2 $2 + 1
      ${Loop}
    ${EndIf}
    ; Garantia para quando não há como rodar como usuário comum (sem área de
    ; trabalho aberta): tira a tarefa e as chaves com ferramentas do Windows.
    nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN "Organizador - Aviso semanal" /F'
    Pop $0
    DeleteRegKey HKCU "Software\Classes\organizador-aviso"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.sthevandev.organizador"
  ${EndIf}
!macroend

; Só se a pessoa marcou "apagar os dados do aplicativo" (ou /DELETEAPPDATA): o
; Tauri apaga as pastas com o identificador do app; a pasta do histórico e do
; aviso se chama "Organizador" e é tratada aqui. Sem isso, ela fica.
; Só os arquivos que o app cria, sem /r, e só se a pasta for uma pasta comum
; (0x400 = FILE_ATTRIBUTE_REPARSE_POINT).
!macro NSIS_HOOK_POSTUNINSTALL
  ; Em perMachine o contexto padrao e "all" ($LOCALAPPDATA viraria ProgramData):
  ; fixa o usuario atual antes de usar a variavel, sem depender do modelo do Tauri.
  SetShellVarContext current
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} "$LOCALAPPDATA" != ""
    System::Call 'kernel32::GetFileAttributesW(w "$LOCALAPPDATA\Organizador") i .r0'
    IntOp $1 $0 & 0x400
    ${If} $0 <> -1
    ${AndIf} $1 = 0
      Delete "$LOCALAPPDATA\Organizador\aviso.json"
      Delete "$LOCALAPPDATA\Organizador\aviso.json.*.tmp"
      Delete "$LOCALAPPDATA\Organizador\historico.json"
      Delete "$LOCALAPPDATA\Organizador\historico.json.*.tmp"
      Delete "$LOCALAPPDATA\Organizador\historico.corrompido.json"
      RMDir "$LOCALAPPDATA\Organizador"
    ${EndIf}
  ${EndIf}
!macroend

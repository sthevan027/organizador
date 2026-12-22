; Ganchos do instalador NSIS (Tauri). Texto simples, sem nada que o usuário digite.

; Antes de apagar os arquivos: o app tira o aviso semanal (tarefa do Agendador
; e chaves do usuário) e sai. Sem janela e sem apagar nada do usuário.
; Em atualização ($UpdateMode = 1) o aviso fica como está.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\organizador.exe" --remover-aviso'
  ${EndIf}
!macroend

; Só se a pessoa marcou "apagar os dados do aplicativo" (ou /DELETEAPPDATA): o
; Tauri apaga as pastas com o identificador do app; a pasta do histórico e do
; aviso se chama "Organizador" e é apagada aqui. Sem isso, ela fica.
!macro NSIS_HOOK_POSTUNINSTALL
  ; Em perMachine o contexto padrao e "all" ($LOCALAPPDATA viraria ProgramData):
  ; fixa o usuario atual antes de usar a variavel, sem depender do modelo do Tauri.
  SetShellVarContext current
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} "$LOCALAPPDATA" != ""
    RMDir /r "$LOCALAPPDATA\Organizador"
  ${EndIf}
!macroend

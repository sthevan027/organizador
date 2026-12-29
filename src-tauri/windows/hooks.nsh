; Ganchos do instalador NSIS (Tauri). Texto simples, sem nada que o usuário digite.

; O app é instalado só dentro de Program Files (vale também para /D=).
!macro NSIS_HOOK_PREINSTALL
  GetFullPathName $0 "$INSTDIR"
  StrLen $1 "$PROGRAMFILES64\"
  StrCpy $2 "$0" $1
  ${If} $2 != "$PROGRAMFILES64\"
    MessageBox MB_ICONSTOP "O Varrebit s${U+00F3} pode ser instalado dentro de Program Files." /SD IDOK
    SetErrorLevel 2
    ; O modelo do Tauri já criou a pasta: sai só se estiver vazia (sem /r e sem
    ; /REBOOTOK) e nenhuma pasta do caminho for atalho (0x400). Atributo ilegível
    ; vem como -1, que também tem o bit. Cada volta encurta o caminho.
    SetOutPath $TEMP
    StrCpy $2 "$0"
    ${Do}
      System::Call 'kernel32::GetFileAttributesW(w r2) i .r1'
      IntOp $1 $1 & 0x400
      ${If} $1 <> 0
        ${ExitDo}
      ${EndIf}
      ${GetParent} "$2" $2
      StrLen $1 $2
    ${LoopUntil} $1 <= 2
    ; Só apaga se a subida chegou à unidade ("C:").
    StrCpy $1 $2 "" 1
    ${If} $1 == ":"
      RMDir "$0"
    ${EndIf}
    Abort
  ${EndIf}
!macroend

; 1 quando a pessoa pediu para apagar os dados (caixa marcada ou /DELETEAPPDATA).
Var ApagarDadosPedido
; 1 quando foi pedido e o app não abriu, não terminou no prazo ou não apagou.
Var DadosPodemTerFicado

; Antes de apagar os arquivos: o app tira o aviso semanal (tarefa do Agendador
; e chaves do usuário) e, se pedido, apaga os dados. Roda como usuário comum,
; nunca como administrador. Em atualização ($UpdateMode = 1) tudo fica como está.
;
; $DeleteAppDataCheckboxState fica em 0 de propósito: o desinstalador não apaga
; nada nas pastas do usuário (só o app faz isso, como usuário comum).
!macro NSIS_HOOK_PREUNINSTALL
  ; Fecha o app antes: aberto, ele seguraria os dados e a chamada abaixo.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  StrCpy $ApagarDadosPedido 0
  StrCpy $DadosPodemTerFicado 0
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    StrCpy $ApagarDadosPedido 1
  ${EndIf}
  StrCpy $DeleteAppDataCheckboxState 0
  ${If} $UpdateMode <> 1
    StrCpy $3 "--remover-aviso"
    ${If} $ApagarDadosPedido = 1
      StrCpy $3 "--remover-aviso --apagar-dados"
    ${EndIf}
    nsis_tauri_utils::RunAsUser "$INSTDIR\varrebit.exe" "$3"
    Pop $0
    ${If} $0 = 0
      ; RunAsUser não espera: aguarda o processo sair (até 30 s).
      StrCpy $2 0
      ${DoWhile} $2 < 60
        Sleep 500
        ; O app avisa que os dados ficaram segurando este mutex. Acesso negado
        ; (5) também quer dizer que ele existe.
        System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "Local\varrebit-dados-ficaram") p .r4 ?e'
        Pop $5
        ${If} $4 <> 0
        ${OrIf} $5 = 5
          ${If} $ApagarDadosPedido = 1
            StrCpy $DadosPodemTerFicado 1
          ${EndIf}
          ${If} $4 <> 0
            System::Call 'kernel32::CloseHandle(p r4)'
          ${EndIf}
        ${EndIf}
        nsis_tauri_utils::FindProcess "varrebit.exe"
        Pop $1
        ${If} $1 <> 0
          ${ExitDo}
        ${EndIf}
        IntOp $2 $2 + 1
      ${Loop}
    ${EndIf}
    ${If} $ApagarDadosPedido = 1
      ${If} $0 <> 0
      ${OrIf} $2 >= 60
        StrCpy $DadosPodemTerFicado 1
      ${EndIf}
    ${EndIf}
    ; Garantia para quando não há como rodar como usuário comum (sem área de
    ; trabalho aberta): tira a tarefa e as chaves com ferramentas do Windows.
    ; A tarefa tem o SID da conta no nome: sai a de quem está desinstalando.
    ; TOKEN_USER começa pelo ponteiro do SID. Sem SID, nada é apagado.
    StrCpy $4 ""
    System::Call 'kernel32::GetCurrentProcess() p .r0'
    System::Call 'advapi32::OpenProcessToken(p r0, i 8, *p .r1) i .r2'
    ${If} $2 <> 0
      System::Alloc 256
      Pop $3
      System::Call 'advapi32::GetTokenInformation(p r1, i 1, p r3, i 256, *i .r0) i .r2'
      ${If} $2 <> 0
        System::Call '*$3(p .r0)'
        System::Call 'advapi32::ConvertSidToStringSidW(p r0, *p .r5) i .r2'
        ${If} $2 <> 0
          System::Call 'kernel32::lstrcpynW(w .r4, p r5, i ${NSIS_MAX_STRLEN})'
          System::Call 'kernel32::LocalFree(p r5)'
        ${EndIf}
      ${EndIf}
      System::Free $3
      System::Call 'kernel32::CloseHandle(p r1)'
    ${EndIf}
    ${If} $4 == "S-1-5-18"
      ; Como SYSTEM não há "a conta": saem as de aviso de todas.
      nsExec::Exec `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "$$env:PSModulePath = $$PSHOME + '\Modules'; Get-ScheduledTask -TaskPath '\' -TaskName 'Varrebit - Aviso semanal*' -ErrorAction SilentlyContinue | Unregister-ScheduledTask -Confirm:$$false"`
      Pop $0
    ${ElseIf} $4 != ""
      nsExec::Exec `"$SYSDIR\schtasks.exe" /Delete /F /TN "Varrebit - Aviso semanal $4"`
      Pop $0
    ${EndIf}
    DeleteRegKey HKCU "Software\Classes\varrebit-aviso"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.sthevandev.varrebit"
  ${EndIf}
!macroend

; As chaves do próprio instalador, que o Tauri só tira junto com os dados.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $ApagarDadosPedido = 1
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
    DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"
  ${EndIf}
  ; Os nomes vão sem expandir: aqui as variáveis podem ser de outra conta. O
  ; código de saída continua o de sucesso, porque o programa saiu.
  ${If} $DadosPodemTerFicado = 1
    MessageBox MB_ICONEXCLAMATION "O Varrebit foi desinstalado, mas os dados dele podem ter ficado neste computador.$\r$\n$\r$\n%LOCALAPPDATA%\Varrebit$\r$\n%LOCALAPPDATA%\com.sthevandev.varrebit$\r$\n%APPDATA%\com.sthevandev.varrebit" /SD IDOK
  ${EndIf}
!macroend

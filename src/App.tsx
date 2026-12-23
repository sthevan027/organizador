import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { comoErroContrato, type Motor } from "./comandos";
import type { PreviaLimpeza } from "./contrato";
import { Controle, SEM_NAV } from "./controle";
import {
  ehEstadoAvisoSemanal,
  ehPaginaHistorico,
  type CodigoErro,
  type ConfigAvisoSemanal,
  type EstadoAvisoSemanal,
  type ResumoLimpeza,
} from "./contrato";
import { nomeDaUnidade } from "./selecao";
import { Atualizacao, instalandoAtualizacao } from "./atualizacao";
import { AnaliseVazia, Analisando, ErroTela } from "./telas/Analisando";
import { AvisoSemanal } from "./telas/Aviso";
import { AvisoVersao, TelaAtualizacao, VersaoNoPe, type Bloqueio } from "./telas/Atualizacao";
import { religarAoEntrarNaTela, type EstadoReligar } from "./telas/Hibernacao";
import { Caixa, Navegacao } from "./telas/comum";
import { Confirmacao } from "./telas/Confirmacao";
import { Historico } from "./telas/Historico";
import { Inicio } from "./telas/Inicio";
import { Lista } from "./telas/Lista";
import { Limpando, ResultadoTela } from "./telas/Limpeza";

const INVALIDA = { codigo: "interno", item: null } as const;

export function App({ motor, topo }: { motor: Motor; topo?: ReactNode }) {
  const controle = useMemo(() => new Controle(motor), [motor]);
  const { tela, analise, marcados, verificando, progAnalise, progLimpeza, erroInicio } = useSyncExternalStore(
    controle.assinar,
    controle.lerEstado,
    controle.lerEstado,
  );
  const atualizacao = useMemo(() => new Atualizacao(motor), [motor]);
  const versao = useSyncExternalStore(atualizacao.assinar, atualizacao.lerEstado, atualizacao.lerEstado);
  const [agora, setAgora] = useState(() => new Date());
  const [ultima, setUltima] = useState<ResumoLimpeza | null | undefined>(undefined);
  const [avisoInicio, setAvisoInicio] = useState<EstadoAvisoSemanal | null | undefined>(undefined);
  const [leituraFalhou, setLeituraFalhou] = useState(false);
  const [hist, setHist] = useState<{
    limpezas: ResumoLimpeza[] | null;
    pagina: number;
    totalPaginas: number;
    local: "d" | "pasta_do_app" | null;
    carregandoMais: boolean;
    erro: CodigoErro | null;
  }>({ limpezas: null, pagina: 0, totalPaginas: 0, local: null, carregandoMais: false, erro: null });
  const [religar, setReligar] = useState<EstadoReligar>({ t: "parado" });
  const [avisoTela, setAvisoTela] = useState<{
    estado: EstadoAvisoSemanal | null;
    erro: CodigoErro | null;
    salvando: boolean;
    versao: number;
  }>({ estado: null, erro: null, salvando: false, versao: 0 });
  const previaConfirmada = useRef<PreviaLimpeza | null>(null);
  // Cada abertura de tela de histórico ou de aviso ganha um número; resposta de abertura antiga é ignorada.
  const pedidoHist = useRef(0);
  const pedidoAviso = useRef(0);

  // O resultado de um "Religar hibernação" antigo não vale numa nova limpeza nem ao reabrir Ajustes.
  useEffect(() => {
    setReligar((r) => religarAoEntrarNaTela(r, tela.t));
  }, [tela.t]);

  // Relógio para a validade da análise.
  useEffect(() => {
    const id = setInterval(() => setAgora(new Date()), 30_000);
    return () => clearInterval(id);
  }, []);

  // Eventos de progresso do motor.
  // Ao abrir, volta para a operação que o motor ainda tem em andamento, se houver.
  useEffect(() => {
    const desligar = controle.conectar();
    void controle.retomar();
    return desligar;
  }, [controle]);

  // Ao abrir, procura uma vez; sem internet não aparece nada.
  useEffect(() => {
    const desligar = atualizacao.conectar();
    void atualizacao.procurar(true);
    return desligar;
  }, [atualizacao]);

  // O foco vai para o título da tela nova, a menos que ela já tenha escolhido um botão.
  useEffect(() => {
    const ativo = document.activeElement;
    if (ativo instanceof HTMLElement && ativo !== document.body && ativo.closest("main") && !ativo.closest(".b-nav")) return;
    document.querySelector<HTMLElement>("main h1")?.focus();
  }, [tela.t]);

  // Início: última limpeza e estado do aviso semanal.
  useEffect(() => {
    if (tela.t !== "inicio") return;
    let vivo = true;
    setLeituraFalhou(false);
    motor
      .historico({ pagina: 0, por_pagina: 1 })
      .then((pg) => {
        if (!vivo) return;
        if (!ehPaginaHistorico(pg)) throw INVALIDA;
        setUltima(pg.limpezas[0] ?? null);
      })
      .catch(() => {
        if (!vivo) return;
        setUltima(null);
        setLeituraFalhou(true);
      });
    motor
      .lerAvisoSemanal()
      .then((a) => vivo && setAvisoInicio(ehEstadoAvisoSemanal(a) ? a : null))
      .catch(() => vivo && setAvisoInicio(null));
    return () => {
      vivo = false;
    };
  }, [tela.t, motor]);

  async function abrirHistorico() {
    const meu = ++pedidoHist.current;
    setHist({ limpezas: null, pagina: 0, totalPaginas: 0, local: null, carregandoMais: false, erro: null });
    controle.irHistorico();
    try {
      const pg = await motor.historico({ pagina: 0, por_pagina: null });
      if (!ehPaginaHistorico(pg)) throw INVALIDA;
      if (meu !== pedidoHist.current) return;
      setHist({
        limpezas: pg.limpezas,
        pagina: pg.pagina,
        totalPaginas: pg.total_paginas,
        local: pg.local,
        carregandoMais: false,
        erro: null,
      });
    } catch (e) {
      if (meu !== pedidoHist.current) return;
      setHist((h) => ({ ...h, erro: comoErroContrato(e).codigo }));
    }
  }

  async function carregarMais() {
    const meu = pedidoHist.current;
    setHist((h) => ({ ...h, carregandoMais: true, erro: null }));
    try {
      const pg = await motor.historico({ pagina: hist.pagina + 1, por_pagina: null });
      if (!ehPaginaHistorico(pg)) throw INVALIDA;
      if (meu !== pedidoHist.current) return;
      setHist((h) => ({
        limpezas: [...(h.limpezas ?? []), ...pg.limpezas],
        pagina: pg.pagina,
        totalPaginas: pg.total_paginas,
        local: pg.local,
        carregandoMais: false,
        erro: null,
      }));
    } catch (e) {
      if (meu !== pedidoHist.current) return;
      setHist((h) => ({ ...h, carregandoMais: false, erro: comoErroContrato(e).codigo }));
    }
  }

  async function abrirAviso() {
    const meu = ++pedidoAviso.current;
    setAvisoTela({ estado: null, erro: null, salvando: false, versao: 0 });
    controle.irAviso();
    try {
      const e = await motor.lerAvisoSemanal();
      if (!ehEstadoAvisoSemanal(e)) throw INVALIDA;
      if (meu !== pedidoAviso.current) return;
      setAvisoTela((a) => ({ ...a, estado: e, versao: a.versao + 1 }));
    } catch (e) {
      if (meu !== pedidoAviso.current) return;
      setAvisoTela((a) => ({ ...a, erro: comoErroContrato(e).codigo }));
    }
  }

  async function religarHibernacao() {
    setReligar({ t: "esperando" });
    try {
      await motor.religarHibernacao();
      setReligar({ t: "ok" });
    } catch (e) {
      setReligar({ t: "erro", codigo: comoErroContrato(e).codigo });
    }
  }

  async function salvarAviso(config: ConfigAvisoSemanal) {
    const meu = pedidoAviso.current;
    setAvisoTela((a) => ({ ...a, salvando: true, erro: null }));
    try {
      const e = await motor.avisoSemanal(config);
      if (!ehEstadoAvisoSemanal(e)) throw INVALIDA;
      if (meu !== pedidoAviso.current) return;
      setAvisoTela((a) => ({ ...a, estado: e, salvando: false, versao: a.versao + 1 }));
    } catch (e) {
      if (meu !== pedidoAviso.current) return;
      const codigo = comoErroContrato(e).codigo;
      if (codigo === "agendamento_falhou") {
        // O Windows não criou o agendamento: o aviso fica desligado.
        setAvisoTela((a) => ({
          ...a,
          salvando: false,
          erro: codigo,
          estado: a.estado
            ? { ...a.estado, config: { ...config, ligado: false }, agendamento_ativo: false, proxima_execucao: null }
            : a.estado,
          versao: a.versao + 1,
        }));
        return;
      }
      // Outros erros: não sabemos o que ficou salvo. Lê de novo em vez de supor.
      try {
        const atual = await motor.lerAvisoSemanal();
        if (!ehEstadoAvisoSemanal(atual)) throw INVALIDA;
        if (meu !== pedidoAviso.current) return;
        setAvisoTela((a) => ({ ...a, salvando: false, erro: codigo, estado: atual, versao: a.versao + 1 }));
      } catch {
        if (meu !== pedidoAviso.current) return;
        // Sem conseguir ler, volta ao estado de "lendo" com erro e botão de tentar de novo.
        setAvisoTela((a) => ({ ...a, salvando: false, erro: codigo, estado: null, versao: a.versao + 1 }));
      }
    }
  }

  const irInicio = () => controle.irInicio();
  const bloqueio: Bloqueio =
    tela.t === "analisando" ? "analise" : tela.t === "limpando" ? "limpeza" : religar.t === "esperando" ? "religar" : null;
  const instalando = instalandoAtualizacao(versao.fase);
  const instalar = () => {
    if (bloqueio) return;
    controle.irAtualizacao();
    void atualizacao.instalar();
  };
  const procurar = () => {
    if (bloqueio) return;
    controle.irAtualizacao();
    void atualizacao.procurar(false);
  };

  // A prévia aceita fica guardada para a lista da tela de limpeza.
  if (tela.t === "confirmacao" && tela.previa) previaConfirmada.current = tela.previa;

  let corpo: ReactNode;
  switch (tela.t) {
    case "inicio":
      corpo = (
        <Inicio
          ultimaLimpeza={ultima}
          leituraFalhou={leituraFalhou}
          aviso={avisoInicio}
          erroAoIniciar={erroInicio}
          onAnalisar={() => void controle.analisar()}
          onHistorico={() => void abrirHistorico()}
          onAviso={() => void abrirAviso()}
          versaoNova={
            <AvisoVersao estado={versao} bloqueio={bloqueio} onAtualizar={instalar} onDepois={() => atualizacao.adiar()} />
          }
        />
      );
      break;
    case "analisando":
      corpo = (
        <Analisando
          progresso={progAnalise}
          cancelando={tela.cancelando}
          erroCancelar={tela.erroCancelar}
          onCancelar={() => void controle.cancelar()}
        />
      );
      break;
    case "erro_analise":
      corpo = (
        <ErroTela
          titulo="A análise não terminou"
          codigo={tela.codigo}
          rotuloAcao="Analisar de novo"
          onAcao={() => void controle.analisar()}
          onInicio={irInicio}
        />
      );
      break;
    case "vazio":
      corpo = <AnaliseVazia onAnalisar={() => void controle.analisar()} onInicio={irInicio} />;
      break;
    case "lista":
      corpo = analise ? (
        <Lista
          analise={analise}
          marcados={marcados}
          agora={agora}
          verificando={verificando}
          erro={tela.erro}
          onAlternar={(c) => controle.alternar(c)}
          onMarcarSeguro={() => controle.marcarSeguro()}
          onVerificar={(c) => void controle.verificar(c)}
          onAbrirDesinstalar={(c) => void controle.abrirDesinstalar(c)}
          onLimpar={() => void controle.irParaConfirmacao()}
          onAnalisarDeNovo={() => void controle.analisar()}
        />
      ) : null;
      break;
    case "confirmacao":
      corpo = (
        <Confirmacao
          previa={tela.previa}
          erro={tela.erro}
          enviando={tela.enviando}
          refeita={tela.refeita}
          validaAte={analise?.valida_ate}
          agora={agora}
          onVoltar={() => controle.voltarParaLista()}
          onConfirmar={() => void controle.confirmar()}
          onAnalisarDeNovo={() => void controle.analisar()}
        />
      );
      break;
    case "limpando":
      corpo = (
        <Limpando
          progresso={progLimpeza}
          previa={previaConfirmada.current}
          nomeAtual={nomeDaUnidade(analise, progLimpeza?.item_atual ?? null)}
          confirmandoCancelar={tela.confirmandoCancelar}
          cancelando={tela.cancelando}
          erroCancelar={tela.erroCancelar}
          onCancelar={() => controle.perguntarCancelarLimpeza(true)}
          onDesistirCancelar={() => controle.perguntarCancelarLimpeza(false)}
          onConfirmarCancelar={() => void controle.cancelar()}
        />
      );
      break;
    case "erro_limpeza":
      corpo = (
        <ErroTela
          titulo={tela.codigo === "limpeza_em_andamento" ? "A limpeza ainda não terminou" : "Não deu para ler o resultado"}
          codigo={tela.codigo}
          rotuloAcao={tela.codigo === "limpeza_em_andamento" ? "Tentar de novo" : "Ver histórico"}
          onAcao={() => (tela.codigo === "limpeza_em_andamento" ? controle.tentarResultadoDeNovo() : void abrirHistorico())}
          onInicio={irInicio}
        />
      );
      break;
    case "resultado":
      corpo = (
        <ResultadoTela
          resultado={tela.resultado}
          foraDaLimpeza={tela.foraDaLimpeza}
          onAnalisarDeNovo={() => void controle.analisar()}
          onHistorico={() => void abrirHistorico()}
          religar={{ estado: religar, onReligar: () => void religarHibernacao() }}
        />
      );
      break;
    case "historico":
      corpo = (
        <Historico
          limpezas={hist.limpezas}
          local={hist.local}
          temMais={hist.limpezas !== null && hist.pagina + 1 < hist.totalPaginas}
          carregandoMais={hist.carregandoMais}
          erro={hist.erro}
          onCarregarMais={() => void carregarMais()}
          onVoltar={irInicio}
        />
      );
      break;
    case "aviso":
      corpo = (
        <AvisoSemanal
          versao={avisoTela.versao}
          estado={avisoTela.estado}
          erro={avisoTela.erro}
          salvando={avisoTela.salvando}
          onSalvar={(c) => void salvarAviso(c)}
          onTentarDeNovo={() => void abrirAviso()}
          onVoltar={irInicio}
          religar={{ estado: religar, onReligar: () => void religarHibernacao() }}
        />
      );
      break;
    case "atualizacao":
      corpo = <TelaAtualizacao estado={versao} bloqueio={bloqueio} onProcurar={procurar} onAtualizar={instalar} />;
      break;
  }

  // Durante a instalação o motor recusa análise e limpeza: não há para onde ir.
  const nav = SEM_NAV.includes(tela.t) || instalando ? null : (
    <nav aria-label="Principal" className="b-nav">
      <button type="button" onClick={irInicio} aria-current={tela.t === "inicio" ? "page" : undefined}>
        Início
      </button>
      <button
        type="button"
        onClick={() => void abrirHistorico()}
        aria-current={tela.t === "historico" ? "page" : undefined}
      >
        Histórico
      </button>
      <button type="button" onClick={() => void abrirAviso()} aria-current={tela.t === "aviso" ? "page" : undefined}>
        Aviso semanal
      </button>
    </nav>
  );

  const pe = (
    <>
      {nav}
      {tela.t === "atualizacao" ? null : (
        <VersaoNoPe estado={versao} bloqueio={bloqueio} onProcurar={procurar} onVer={() => controle.irAtualizacao()} />
      )}
    </>
  );

  return (
    <div className="app">
      {motor.ehExemplo ? (
        <Caixa tipo="exemplo" titulo="DADOS DE EXEMPLO.">
          Nomes, tamanhos e pastas são inventados. Nada aqui vem do seu computador e nada será apagado.
        </Caixa>
      ) : null}
      {topo}
      <Navegacao.Provider value={pe}>{corpo}</Navegacao.Provider>
    </div>
  );
}

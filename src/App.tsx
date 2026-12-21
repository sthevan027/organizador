import { useEffect, useRef, useState, type ReactNode } from "react";
import { comoErroContrato, type Motor } from "./comandos";
import {
  codigosMarcadosDeInicio,
  ehAnalise,
  ehEstadoAvisoSemanal,
  ehItem,
  ehPaginaHistorico,
  ehPreviaLimpeza,
  ehResultadoLimpeza,
  type Analise,
  type CodigoErro,
  type CodigoItem,
  type ConfigAvisoSemanal,
  type EstadoAvisoSemanal,
  type IdOperacao,
  type PreviaLimpeza,
  type ProgressoAnalise,
  type ProgressoLimpeza,
  type ResultadoLimpeza,
  type ResumoLimpeza,
} from "./contrato";
import {
  alternar,
  marcarGrupoSeguro,
  nomeDaUnidade,
  podeMarcar,
  removerInvalidas,
  substituirItem,
  type Marcados,
} from "./selecao";
import { AnaliseVazia, Analisando, ErroTela } from "./telas/Analisando";
import { AvisoSemanal } from "./telas/Aviso";
import { Caixa } from "./telas/comum";
import { Confirmacao } from "./telas/Confirmacao";
import { Historico } from "./telas/Historico";
import { Inicio } from "./telas/Inicio";
import { Lista } from "./telas/Lista";
import { Limpando, ResultadoTela } from "./telas/Limpeza";

type Tela =
  | { t: "inicio" }
  | { t: "analisando"; cancelando: boolean }
  | { t: "erro_analise"; codigo: CodigoErro | null }
  | { t: "vazio" }
  | { t: "lista"; erro: CodigoErro | null }
  | { t: "confirmacao"; previa: PreviaLimpeza | null; erro: CodigoErro | null; enviando: boolean }
  | { t: "limpando"; confirmandoCancelar: boolean }
  | { t: "erro_limpeza"; codigo: CodigoErro | null }
  | { t: "resultado"; resultado: ResultadoLimpeza }
  | { t: "historico" }
  | { t: "aviso" };

const SEM_NAV: readonly Tela["t"][] = ["analisando", "limpando"];
const INVALIDA = { codigo: "interno", item: null } as const;

export function App({ motor, topo }: { motor: Motor; topo?: ReactNode }) {
  const [tela, setTela] = useState<Tela>({ t: "inicio" });
  const [analise, setAnalise] = useState<Analise | null>(null);
  const [marcados, setMarcados] = useState<Marcados>(new Set());
  const [verificando, setVerificando] = useState<ReadonlySet<CodigoItem>>(new Set());
  const [agora, setAgora] = useState(() => new Date());
  const [progAnalise, setProgAnalise] = useState<ProgressoAnalise | null>(null);
  const [progLimpeza, setProgLimpeza] = useState<ProgressoLimpeza | null>(null);
  const [ultima, setUltima] = useState<ResumoLimpeza | null | undefined>(undefined);
  const [avisoInicio, setAvisoInicio] = useState<EstadoAvisoSemanal | null | undefined>(undefined);
  const [leituraFalhou, setLeituraFalhou] = useState(false);
  const [erroInicio, setErroInicio] = useState<CodigoErro | null>(null);
  const [hist, setHist] = useState<{
    limpezas: ResumoLimpeza[] | null;
    pagina: number;
    totalPaginas: number;
    local: "d" | "pasta_do_app" | null;
    carregandoMais: boolean;
    erro: CodigoErro | null;
  }>({ limpezas: null, pagina: 0, totalPaginas: 0, local: null, carregandoMais: false, erro: null });
  const [avisoTela, setAvisoTela] = useState<{
    estado: EstadoAvisoSemanal | null;
    erro: CodigoErro | null;
    salvando: boolean;
    versao: number;
  }>({ estado: null, erro: null, salvando: false, versao: 0 });
  const operacao = useRef<IdOperacao | null>(null);
  const telaRef = useRef(tela);
  telaRef.current = tela;

  // Relógio para a validade da análise.
  useEffect(() => {
    const id = setInterval(() => setAgora(new Date()), 30_000);
    return () => clearInterval(id);
  }, []);

  // O foco vai para o título da tela nova, a menos que ela já tenha escolhido um botão.
  useEffect(() => {
    const ativo = document.activeElement;
    if (ativo instanceof HTMLElement && ativo !== document.body && ativo.closest("main")) return;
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

  // Progresso vindo do motor. O motor faz uma coisa de cada vez.
  const aoProgressoAnalise = useRef<(p: ProgressoAnalise) => void>(() => {});
  aoProgressoAnalise.current = (p) => {
    if (telaRef.current.t !== "analisando") return;
    setProgAnalise(p);
    if (p.estado === "concluida") void carregarAnalise(p.operacao_id);
    else if (p.estado === "falhou") setTela({ t: "erro_analise", codigo: p.erro });
    else if (p.estado === "cancelada") setTela({ t: "inicio" });
  };
  const aoProgressoLimpeza = useRef<(p: ProgressoLimpeza) => void>(() => {});
  aoProgressoLimpeza.current = (p) => {
    if (telaRef.current.t !== "limpando") return;
    setProgLimpeza(p);
    if (p.estado === "concluida" || p.estado === "cancelada" || p.estado === "falhou") {
      void carregarResultado(p.operacao_id);
    }
  };
  useEffect(() => {
    let vivo = true;
    const offs: Array<() => void> = [];
    const guardar = (off: () => void) => (vivo ? offs.push(off) : off());
    void motor.ouvirProgressoAnalise((p) => aoProgressoAnalise.current(p)).then(guardar);
    void motor.ouvirProgressoLimpeza((p) => aoProgressoLimpeza.current(p)).then(guardar);
    return () => {
      vivo = false;
      offs.forEach((o) => o());
    };
  }, [motor]);

  async function carregarAnalise(id: IdOperacao) {
    try {
      const a = await motor.resultadoAnalise(id);
      if (!ehAnalise(a)) throw INVALIDA;
      setAnalise(a);
      if (a.itens.length === 0) {
        setTela({ t: "vazio" });
        return;
      }
      setMarcados(new Set(codigosMarcadosDeInicio(a).filter((c) => podeMarcar(a, c))));
      setTela({ t: "lista", erro: null });
    } catch (e) {
      setTela({ t: "erro_analise", codigo: comoErroContrato(e).codigo });
    }
  }

  async function carregarResultado(id: IdOperacao) {
    try {
      const r = await motor.resultadoLimpeza(id);
      if (!ehResultadoLimpeza(r)) throw INVALIDA;
      setTela({ t: "resultado", resultado: r });
    } catch (e) {
      setTela({ t: "erro_limpeza", codigo: comoErroContrato(e).codigo });
    }
  }

  async function analisar() {
    setErroInicio(null);
    setProgAnalise(null);
    setTela({ t: "analisando", cancelando: false });
    try {
      const { analise_id } = await motor.iniciarAnalise();
      operacao.current = analise_id;
    } catch (e) {
      const codigo = comoErroContrato(e).codigo;
      if (codigo === "ja_existe_operacao_em_andamento") {
        setErroInicio(codigo);
        setTela({ t: "inicio" });
      } else {
        setTela({ t: "erro_analise", codigo });
      }
    }
  }

  async function cancelarOperacao() {
    try {
      const id = operacao.current ?? (await motor.operacaoAtual())?.operacao_id;
      if (id) await motor.cancelar(id);
    } catch {
      // Se o cancelamento falhar, a operação segue e o fim chega pelo progresso.
    }
  }

  async function irParaConfirmacao() {
    if (!analise) return;
    setTela({ t: "confirmacao", previa: null, erro: null, enviando: false });
    try {
      const previa = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: [...marcados] });
      if (!ehPreviaLimpeza(previa)) throw INVALIDA;
      setTela({ t: "confirmacao", previa, erro: null, enviando: false });
    } catch (e) {
      setTela({ t: "confirmacao", previa: null, erro: comoErroContrato(e).codigo, enviando: false });
    }
  }

  async function confirmar() {
    const t = telaRef.current;
    if (!analise || t.t !== "confirmacao" || t.previa === null) return;
    const previa = t.previa;
    // Só vão os códigos que NÃO serão pulados, e o total é o da prévia.
    const codigos = previa.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo);
    if (codigos.length === 0) return;
    setProgLimpeza(null);
    setTela({ t: "limpando", confirmandoCancelar: false });
    try {
      const { limpeza_id } = await motor.limpar({
        analise_id: analise.analise_id,
        codigos,
        confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total },
      });
      operacao.current = limpeza_id;
    } catch (e) {
      setTela({ t: "confirmacao", previa, erro: comoErroContrato(e).codigo, enviando: false });
    }
  }

  async function verificar(codigo: CodigoItem) {
    if (!analise) return;
    setVerificando((v) => new Set(v).add(codigo));
    try {
      const novo = await motor.verificarItem(analise.analise_id, codigo);
      if (!ehItem(novo)) throw INVALIDA;
      const atualizada = substituirItem(analise, novo);
      setAnalise(atualizada);
      setMarcados((m) => removerInvalidas(atualizada, m));
      setTela({ t: "lista", erro: null });
    } catch (e) {
      setTela({ t: "lista", erro: comoErroContrato(e).codigo });
    } finally {
      setVerificando((v) => {
        const n = new Set(v);
        n.delete(codigo);
        return n;
      });
    }
  }

  async function abrirDesinstalar(codigo: CodigoItem) {
    if (!analise) return;
    try {
      await motor.executarAcaoItem({ analise_id: analise.analise_id, codigo, acao: "abrir_desinstalar" });
    } catch (e) {
      setTela({ t: "lista", erro: comoErroContrato(e).codigo });
    }
  }

  async function abrirHistorico() {
    setHist({ limpezas: null, pagina: 0, totalPaginas: 0, local: null, carregandoMais: false, erro: null });
    setTela({ t: "historico" });
    try {
      const pg = await motor.historico({ pagina: 0, por_pagina: null });
      if (!ehPaginaHistorico(pg)) throw INVALIDA;
      setHist({
        limpezas: pg.limpezas,
        pagina: pg.pagina,
        totalPaginas: pg.total_paginas,
        local: pg.local,
        carregandoMais: false,
        erro: null,
      });
    } catch (e) {
      setHist((h) => ({ ...h, erro: comoErroContrato(e).codigo }));
    }
  }

  async function carregarMais() {
    setHist((h) => ({ ...h, carregandoMais: true, erro: null }));
    try {
      const pg = await motor.historico({ pagina: hist.pagina + 1, por_pagina: null });
      if (!ehPaginaHistorico(pg)) throw INVALIDA;
      setHist((h) => ({
        limpezas: [...(h.limpezas ?? []), ...pg.limpezas],
        pagina: pg.pagina,
        totalPaginas: pg.total_paginas,
        local: pg.local,
        carregandoMais: false,
        erro: null,
      }));
    } catch (e) {
      setHist((h) => ({ ...h, carregandoMais: false, erro: comoErroContrato(e).codigo }));
    }
  }

  async function abrirAviso() {
    setAvisoTela({ estado: null, erro: null, salvando: false, versao: 0 });
    setTela({ t: "aviso" });
    try {
      const e = await motor.lerAvisoSemanal();
      if (!ehEstadoAvisoSemanal(e)) throw INVALIDA;
      setAvisoTela((a) => ({ ...a, estado: e, versao: a.versao + 1 }));
    } catch (e) {
      setAvisoTela((a) => ({ ...a, erro: comoErroContrato(e).codigo }));
    }
  }

  async function salvarAviso(config: ConfigAvisoSemanal) {
    setAvisoTela((a) => ({ ...a, salvando: true, erro: null }));
    try {
      const e = await motor.avisoSemanal(config);
      if (!ehEstadoAvisoSemanal(e)) throw INVALIDA;
      setAvisoTela((a) => ({ ...a, estado: e, salvando: false, versao: a.versao + 1 }));
    } catch (e) {
      // Se o Windows não criou o agendamento, o aviso fica desligado.
      setAvisoTela((a) => ({
        ...a,
        salvando: false,
        erro: comoErroContrato(e).codigo,
        estado: a.estado
          ? { ...a.estado, config: { ...config, ligado: false }, agendamento_ativo: false, proxima_execucao: null }
          : a.estado,
        versao: a.versao + 1,
      }));
    }
  }

  const irInicio = () => {
    setAnalise(null);
    setTela({ t: "inicio" });
  };

  let corpo: ReactNode;
  switch (tela.t) {
    case "inicio":
      corpo = (
        <Inicio
          ultimaLimpeza={ultima}
          leituraFalhou={leituraFalhou}
          aviso={avisoInicio}
          erroAoIniciar={erroInicio}
          onAnalisar={() => void analisar()}
          onHistorico={() => void abrirHistorico()}
          onAviso={() => void abrirAviso()}
        />
      );
      break;
    case "analisando":
      corpo = (
        <Analisando
          progresso={progAnalise}
          cancelando={tela.cancelando}
          onCancelar={() => {
            setTela({ t: "analisando", cancelando: true });
            void cancelarOperacao();
          }}
        />
      );
      break;
    case "erro_analise":
      corpo = (
        <ErroTela
          titulo="A análise não terminou"
          codigo={tela.codigo}
          rotuloAcao="Analisar de novo"
          onAcao={() => void analisar()}
          onInicio={irInicio}
        />
      );
      break;
    case "vazio":
      corpo = <AnaliseVazia onAnalisar={() => void analisar()} onInicio={irInicio} />;
      break;
    case "lista":
      corpo = analise ? (
        <Lista
          analise={analise}
          marcados={marcados}
          agora={agora}
          verificando={verificando}
          erro={tela.erro}
          onAlternar={(c) => setMarcados((m) => alternar(analise, m, c))}
          onMarcarSeguro={() => setMarcados((m) => marcarGrupoSeguro(analise, m))}
          onVerificar={(c) => void verificar(c)}
          onAbrirDesinstalar={(c) => void abrirDesinstalar(c)}
          onLimpar={() => void irParaConfirmacao()}
          onAnalisarDeNovo={() => void analisar()}
        />
      ) : null;
      break;
    case "confirmacao":
      corpo = (
        <Confirmacao
          previa={tela.previa}
          erro={tela.erro}
          enviando={tela.enviando}
          onVoltar={() => setTela({ t: "lista", erro: null })}
          onConfirmar={() => void confirmar()}
          onAnalisarDeNovo={() => void analisar()}
        />
      );
      break;
    case "limpando":
      corpo = (
        <Limpando
          progresso={progLimpeza}
          nomeAtual={nomeDaUnidade(analise, progLimpeza?.item_atual ?? null)}
          confirmandoCancelar={tela.confirmandoCancelar}
          onCancelar={() => setTela({ t: "limpando", confirmandoCancelar: true })}
          onDesistirCancelar={() => setTela({ t: "limpando", confirmandoCancelar: false })}
          onConfirmarCancelar={() => {
            setTela({ t: "limpando", confirmandoCancelar: false });
            void cancelarOperacao();
          }}
        />
      );
      break;
    case "erro_limpeza":
      corpo = (
        <ErroTela
          titulo="Não deu para ler o resultado"
          codigo={tela.codigo}
          rotuloAcao="Ver histórico"
          onAcao={() => void abrirHistorico()}
          onInicio={irInicio}
        />
      );
      break;
    case "resultado":
      corpo = (
        <ResultadoTela
          resultado={tela.resultado}
          onAnalisarDeNovo={() => void analisar()}
          onHistorico={() => void abrirHistorico()}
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
          key={avisoTela.versao}
          estado={avisoTela.estado}
          erro={avisoTela.erro}
          salvando={avisoTela.salvando}
          onSalvar={(c) => void salvarAviso(c)}
          onVoltar={irInicio}
        />
      );
      break;
  }

  return (
    <div className="app">
      {motor.ehExemplo ? (
        <Caixa tipo="exemplo" titulo="DADOS DE EXEMPLO.">
          Nomes, tamanhos e pastas são inventados. Nada aqui vem do seu computador e nada será apagado.
        </Caixa>
      ) : null}
      {topo}
      {SEM_NAV.includes(tela.t) ? null : (
        <nav aria-label="Principal" className="nav">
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
      )}
      <main>{corpo}</main>
    </div>
  );
}

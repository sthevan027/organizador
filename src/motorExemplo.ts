// Motor de EXEMPLO: tudo aqui é inventado e nada é apagado. Serve para ver as telas.
// Usa a mesma porta (`Motor`) do motor real. Nomes e pastas são fictícios.
import type { Motor } from "./comandos";
import {
  VALIDADE_ANALISE_MINUTOS,
  type Analise,
  type CodigoErro,
  type CodigoItem,
  type ConfigAvisoSemanal,
  type EstadoAvisoSemanal,
  type EstadoOperacao,
  type ErroContrato,
  type IdOperacao,
  type Item,
  type ItemApagado,
  type ItemPrevia,
  type ItemPulado,
  type ErroItem,
  type OperacaoAtual,
  type PaginaHistorico,
  type PedidoLimpeza,
  type PedidoPrevia,
  type PreviaLimpeza,
  type ProgressoAnalise,
  type ProgressoAtualizacao,
  type ProgressoLimpeza,
  type ResultadoLimpeza,
  type ResumoLimpeza,
  type SubItem,
} from "./contrato";
import { PARTES } from "./partes";

export type Cenario = "normal" | "vazio" | "erro_analise" | "analise_velha" | "admin_negado" | "lista_mudou" | "resultado_incerto"
  | "atualizacao" | "atualizacao_sem_internet" | "atualizacao_negada" | "atualizacao_mudou";

export const CENARIOS: readonly { id: Cenario; nome: string }[] = [
  { id: "normal", nome: "Tudo certo" },
  { id: "vazio", nome: "Nada para limpar" },
  { id: "erro_analise", nome: "Erro na análise" },
  { id: "analise_velha", nome: "Análise velha" },
  { id: "admin_negado", nome: "Permissão negada" },
  { id: "lista_mudou", nome: "Lista muda antes de limpar" },
  { id: "resultado_incerto", nome: "Resultado não confirmado" },
  { id: "atualizacao", nome: "Versão nova disponível" },
  { id: "atualizacao_sem_internet", nome: "Sem internet para atualizar" },
  { id: "atualizacao_negada", nome: "Atualização: permissão negada" },
  { id: "atualizacao_mudou", nome: "Sai outra versão antes de instalar" },
];

const MB = 1_000_000;
const GB = 1_000_000_000;

const SEM_USO = { acao: null, ultimo_uso: null, ultimo_uso_confiavel: false } as const;

function sub(codigo: string, nome: string, caminho: string, mb: number, arquivos: number): SubItem {
  return {
    codigo,
    nome,
    caminho_exibicao: caminho,
    tamanho_bytes: mb * MB,
    tamanho_estimado: false,
    quantidade_arquivos: arquivos,
    bloqueio: null,
  };
}

function comSubs(base: Omit<Item, "tamanho_bytes" | "quantidade_arquivos" | "sub_itens">, subs: SubItem[]): Item {
  return {
    ...base,
    tamanho_bytes: subs.reduce((s, x) => s + x.tamanho_bytes, 0),
    quantidade_arquivos: subs.reduce((s, x) => s + x.quantidade_arquivos, 0),
    sub_itens: subs,
  };
}

/** Itens inventados. Nenhum nome ou pasta é real. */
export function itensDeExemplo(): Item[] {
  const simples = (
    codigo: string,
    nome: string,
    explicacao: string,
    extra: Partial<Item>,
  ): Item => ({
    codigo,
    nome,
    explicacao,
    motivo_listagem: null,
    grupo: "voce_decide",
    estado: "disponivel",
    destino: "definitivo",
    tamanho_bytes: 0,
    tamanho_estimado: false,
    quantidade_arquivos: 0,
    precisa_admin: false,
    vem_marcado: false,
    bloqueio: null,
    sub_itens: [],
    ...SEM_USO,
    ...extra,
  });

  return [
    simples("temporarios_usuario", "Arquivos temporários", "Sobras de programas que o Windows deixa para trás.", {
      grupo: "seguro",
      motivo_listagem: "mais_de_7_dias",
      tamanho_bytes: 1_200 * MB,
      quantidade_arquivos: 3_400,
      vem_marcado: true,
    }),
    simples("relatorios_erro", "Relatórios de erro do Windows", "Cópias de erros que o Windows guardou para enviar.", {
      grupo: "seguro",
      motivo_listagem: "mais_de_30_dias",
      tamanho_bytes: 340 * MB,
      quantidade_arquivos: 210,
      vem_marcado: true,
    }),
    simples("cache_navegador", "Cache do navegador", "Cópias de páginas que o navegador guarda para abrir mais rápido.", {
      motivo_listagem: "cache_refeito_sozinho",
      estado: "bloqueado",
      bloqueio: { codigo: "navegador_aberto" },
      tamanho_bytes: 2_100 * MB,
      quantidade_arquivos: 5_800,
    }),
    simples("cache_npm", "Cache de ferramentas de programação", "Pacotes baixados que as ferramentas refazem sozinhas.", {
      motivo_listagem: "cache_refeito_sozinho",
      tamanho_bytes: 900 * MB,
      quantidade_arquivos: 12_000,
    }),
    comSubs(
      simples("pastas_compilacao", "Pastas de compilação", "Resultado de compilar projetos. Dá para gerar de novo.", {
        motivo_listagem: "pasta_de_compilacao",
      }),
      [
        sub("compilacao_projeto_a", "Projeto Exemplo A", "C:\\Exemplo\\Projetos\\ProjetoA\\build", 480, 1_200),
        sub("compilacao_projeto_b", "Projeto Exemplo B", "C:\\Exemplo\\Projetos\\ProjetoB\\build", 310, 800),
      ],
    ),
    comSubs(
      simples("node_modules_parados", "Pastas de bibliotecas de projetos parados", "Bibliotecas baixadas de projetos sem mexida há tempo.", {
        motivo_listagem: "projeto_parado_ha_60_dias",
      }),
      [
        sub("node_modules_projeto_a", "Projeto Exemplo A", "C:\\Exemplo\\Projetos\\ProjetoA\\node_modules", 650, 9_000),
        sub("node_modules_projeto_c", "Projeto Exemplo C", "C:\\Exemplo\\Projetos\\ProjetoC\\node_modules", 420, 6_500),
      ],
    ),
    simples("lixeira", "Lixeira", "Esvazia a Lixeira do Windows. Não dá para desfazer.", {
      tamanho_bytes: 4_000 * MB,
      quantidade_arquivos: 640,
    }),
    simples("hibernacao", "Arquivo de hibernação", "Arquivo que o Windows usa para hibernar. Pede permissão do Windows.", {
      estado: "precisa_admin",
      precisa_admin: true,
      tamanho_bytes: 6_400 * MB,
      tamanho_estimado: true,
      quantidade_arquivos: 1,
    }),
    comSubs(
      simples("downloads_antigos", "Downloads antigos", "Arquivos da pasta Downloads com mais de 30 dias.", {
        motivo_listagem: "mais_de_30_dias",
        destino: "lixeira",
      }),
      [
        sub("download_exemplo_01", "instalador-exemplo.exe", "C:\\Exemplo\\Downloads\\instalador-exemplo.exe", 850, 1),
        sub("download_exemplo_02", "video-exemplo.mp4", "C:\\Exemplo\\Downloads\\video-exemplo.mp4", 1_400, 1),
        sub("download_exemplo_03", "documentos-exemplo.zip", "C:\\Exemplo\\Downloads\\documentos-exemplo.zip", 220, 1),
      ],
    ),
    comSubs(
      simples("restos_programas", "Possíveis restos de programas", "Pastas de programas que não achamos mais instalados. Podem ser de um programa que guarda dados em outro lugar.", {
        motivo_listagem: "programa_nao_encontrado",
        destino: "lixeira",
      }),
      [
        sub("resto_programa_01", "Programa Exemplo Um", "C:\\Exemplo\\Dados\\ProgramaUm", 520, 340),
        sub("resto_programa_02", "Programa Exemplo Dois", "C:\\Exemplo\\Dados\\ProgramaDois", 180, 90),
      ],
    ),
    simples("programa_grande_01", "Programa Grande Exemplo A", "Um dos maiores programas instalados.", {
      grupo: "so_para_saber",
      destino: null,
      motivo_listagem: "maior_programa_instalado",
      tamanho_bytes: 8_200 * MB,
      acao: "abrir_desinstalar",
      ultimo_uso: "2026-03-14T12:00:00Z",
      ultimo_uso_confiavel: true,
    }),
    simples("programa_grande_02", "Programa Grande Exemplo B", "Um dos maiores programas instalados.", {
      grupo: "so_para_saber",
      destino: null,
      motivo_listagem: "maior_programa_instalado",
      tamanho_bytes: 5_600 * MB,
      acao: "abrir_desinstalar",
    }),
  ];
}

function erro(codigo: CodigoErro, item: CodigoItem | null = null): ErroContrato {
  return { codigo, item };
}

const espera = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

export interface OpcoesExemplo {
  cenario?: Cenario;
  /** Pausa entre passos de análise e limpeza. Nos testes: 0. */
  passoMs?: number;
  agora?: () => Date;
}

export interface MotorExemplo extends Motor {
  cenario: Cenario;
  definirCenario(c: Cenario): void;
  /** Só no exemplo/testes: simula o clique no aviso com o app já aberto. */
  simularAbertoPeloAviso(): void;
}

/** Em qual das partes da análise cada item de exemplo aparece. */
function parteDoItem(codigo: string): string {
  if ((PARTES as readonly string[]).includes(codigo)) return codigo;
  if (codigo === "cache_navegador") return "cache_chrome";
  if (codigo === "node_modules_parados") return "pastas_compilacao";
  return "programas_grandes";
}

export function criarMotorExemplo(opcoes: OpcoesExemplo = {}): MotorExemplo {
  const passoMs = opcoes.passoMs ?? 700;
  const agora = opcoes.agora ?? (() => new Date());
  let cenario: Cenario = opcoes.cenario ?? "normal";
  let contador = 0;
  const analises = new Map<IdOperacao, Analise>();
  /** Análises que não terminaram: como no motor, continuam conhecidas. */
  const semResultado = new Map<IdOperacao, "cancelada" | "falhou">();
  const usadas = new Set<IdOperacao>();
  /** A última prévia de cada análise: só ela vale, uma vez e com exatamente os códigos dela. */
  const previas = new Map<IdOperacao, { id: string; codigos: string }>();
  /** No cenário "lista_mudou": análises em que a lista já mudou uma vez. */
  const mudaram = new Set<IdOperacao>();
  const resultados = new Map<IdOperacao, ResultadoLimpeza>();
  const historicoLista: ResumoLimpeza[] = historicoInicial();
  let atual: OperacaoAtual | null = null;
  let cancelaPedido = false;
  const ouvintesAnalise = new Set<(p: ProgressoAnalise) => void>();
  const ouvintesLimpeza = new Set<(p: ProgressoLimpeza) => void>();
  const ouvintesAviso = new Set<() => void>();
  const ouvintesAtualizacao = new Set<(p: ProgressoAtualizacao) => void>();
  let atualizando = false;
  /** No cenário "atualizacao_mudou": a versão nova trocou depois do primeiro clique. */
  let outraVersao = false;
  let aviso: EstadoAvisoSemanal = {
    config: { ligado: false, dia: "domingo", hora: 18, minuto: 0 },
    agendamento_ativo: false,
    proxima_execucao: null,
    ultimo_resultado: null,
  };

  const novoId = (prefixo: string) => `${prefixo}_exemplo_${++contador}`;

  function montarAnalise(id: IdOperacao): Analise {
    const base = agora().getTime();
    const criada = cenario === "analise_velha" ? base - 40 * 60_000 : base;
    return {
      analise_id: id,
      criada_em: new Date(criada).toISOString(),
      valida_ate: new Date(criada + VALIDADE_ANALISE_MINUTOS * 60_000).toISOString(),
      itens: cenario === "vazio" ? [] : itensDeExemplo(),
    };
  }

  function acharUnidade(analise: Analise, codigo: CodigoItem) {
    for (const item of analise.itens) {
      if (item.codigo === codigo) return { item, sub: null as SubItem | null };
      const s = item.sub_itens.find((x) => x.codigo === codigo);
      if (s) return { item, sub: s };
    }
    return null;
  }

  /** A análise terminada, com as mesmas recusas do motor. */
  function pegarAnalise(id: IdOperacao): Analise {
    const fim = semResultado.get(id);
    if (fim) throw erro(fim === "cancelada" ? "operacao_cancelada" : "interno");
    const a = analises.get(id);
    if (!a) throw erro("analise_nao_encontrada");
    if (atual?.operacao_id === id) throw erro("analise_em_andamento");
    return a;
  }

  async function rodarAnalise(id: IdOperacao) {
    const analise = analises.get(id)!;
    const total = analise.itens.length === 0 ? 1 : PARTES.length;
    let bytes = 0;
    const emitir = (p: Omit<ProgressoAnalise, "operacao_id">) => {
      for (const o of ouvintesAnalise) o({ operacao_id: id, ...p });
    };
    emitir({ estado: "em_andamento", item_atual: null, itens_concluidos: 0, itens_total: null, bytes_encontrados: 0, erro: null });
    for (let i = 0; i < total; i++) {
      await espera(passoMs);
      if (cancelaPedido) {
        emitir({ estado: "cancelando", item_atual: null, itens_concluidos: i, itens_total: total, bytes_encontrados: bytes, erro: null });
        await espera(passoMs);
        atual = null;
        semResultado.set(id, "cancelada");
        emitir({ estado: "cancelada", item_atual: null, itens_concluidos: i, itens_total: total, bytes_encontrados: bytes, erro: null });
        return;
      }
      if (cenario === "erro_analise" && i === 3) {
        atual = null;
        semResultado.set(id, "falhou");
        emitir({ estado: "falhou", item_atual: null, itens_concluidos: i, itens_total: total, bytes_encontrados: bytes, erro: "sem_permissao" });
        return;
      }
      for (const item of analise.itens) {
        if (parteDoItem(item.codigo) === PARTES[i]) bytes += item.tamanho_bytes;
      }
      emitir({
        estado: "em_andamento",
        item_atual: PARTES[i] ?? null,
        itens_concluidos: i + 1,
        itens_total: total,
        bytes_encontrados: bytes,
        erro: null,
      });
    }
    atual = null;
    emitir({ estado: "concluida", item_atual: null, itens_concluidos: total, itens_total: total, bytes_encontrados: bytes, erro: null });
  }

  function calcular(pedido: PedidoPrevia): Omit<PreviaLimpeza, "previa_id"> {
    const analise = pegarAnalise(pedido.analise_id);
    if (new Date(analise.valida_ate).getTime() <= agora().getTime()) throw erro("analise_expirada");
    if (pedido.codigos.length === 0) throw erro("nenhum_item_selecionado");
    const itens: ItemPrevia[] = [];
    for (const codigo of pedido.codigos) {
      const u = acharUnidade(analise, codigo);
      if (!u) throw erro("item_desconhecido", codigo);
      if (u.item.grupo === "so_para_saber") throw erro("item_nao_limpavel", codigo);
      if (u.sub === null && u.item.sub_itens.length > 0) throw erro("item_tem_sub_itens", codigo);
      if ((u.sub ? u.sub.bloqueio : u.item.bloqueio) !== null) throw erro("item_bloqueado", codigo);
      const destino = u.item.destino ?? "definitivo";
      itens.push({
        codigo,
        item_pai: u.sub ? u.item.codigo : null,
        nome: u.sub?.nome ?? u.item.nome,
        destino,
        tamanho_bytes: u.sub?.tamanho_bytes ?? u.item.tamanho_bytes,
        tamanho_estimado: u.sub?.tamanho_estimado ?? u.item.tamanho_estimado,
        precisa_admin: u.sub === null && u.item.precisa_admin,
        sera_pulado: codigo === "compilacao_projeto_b" ? "em_uso" : null,
      });
    }
    const soma = (pulado: boolean, destino?: "lixeira" | "definitivo") =>
      itens
        .filter((i) => (i.sera_pulado !== null) === pulado && (destino === undefined || i.destino === destino))
        .reduce((s, i) => s + i.tamanho_bytes, 0);
    const lixeira = soma(false, "lixeira");
    const definitivo = soma(false, "definitivo");
    return {
      analise_id: pedido.analise_id,
      bytes_total: lixeira + definitivo,
      bytes_para_lixeira: lixeira,
      bytes_definitivos: definitivo,
      bytes_pulados: soma(true),
      itens,
      com_admin: itens.filter((i) => i.precisa_admin && i.sera_pulado === null).map((i) => i.codigo),
    };
  }

  async function rodarLimpeza(limpezaId: IdOperacao, pedido: PedidoLimpeza, p: Omit<PreviaLimpeza, "previa_id">) {
    const analise = pegarAnalise(pedido.analise_id);
    const inicio = agora();
    const apagados: ItemApagado[] = [];
    const pulados: ItemPulado[] = [];
    const erros: ErroItem[] = [];
    let liberados = 0;
    let lixeira = 0;
    let estadoFinal: EstadoOperacao = "concluida";
    const itens = p.itens.filter((i) => i.sera_pulado === null);
    const emitir = (estado: EstadoOperacao, atualCodigo: CodigoItem | null, feitos: number) => {
      for (const o of ouvintesLimpeza) {
        o({
          operacao_id: limpezaId,
          estado,
          item_atual: atualCodigo,
          itens_concluidos: feitos,
          itens_total: itens.length,
          bytes_liberados: liberados,
          bytes_enviados_lixeira: lixeira,
          erro: null,
        });
      }
    };
    emitir("em_andamento", null, 0);
    for (let i = 0; i < itens.length; i++) {
      const it = itens[i]!;
      await espera(passoMs);
      const u = acharUnidade(analise, it.codigo);
      const arquivos = u?.sub?.quantidade_arquivos ?? u?.item.quantidade_arquivos ?? 0;
      if (cancelaPedido) {
        estadoFinal = "cancelada";
        for (const resto of itens.slice(i)) {
          const r = acharUnidade(analise, resto.codigo);
          pulados.push({
            codigo: resto.codigo,
            item_pai: resto.item_pai,
            nome: resto.nome,
            motivo: "cancelado",
            arquivos_pulados: r?.sub?.quantidade_arquivos ?? r?.item.quantidade_arquivos ?? 0,
            bytes_nao_apagados: resto.tamanho_bytes,
          });
        }
        emitir("cancelando", null, i);
        await espera(passoMs);
        break;
      }
      if (it.codigo === "hibernacao" && cenario === "admin_negado") {
        erros.push({ codigo: it.codigo, item_pai: null, nome: it.nome, erro: "admin_negado", bytes_nao_apagados: it.tamanho_bytes });
      } else if (it.codigo === "hibernacao" && cenario === "resultado_incerto") {
        pulados.push({ codigo: it.codigo, item_pai: null, nome: it.nome, motivo: "resultado_incerto", arquivos_pulados: arquivos, bytes_nao_apagados: it.tamanho_bytes });
      } else if (it.codigo === "temporarios_usuario") {
        // Item limpo em parte: uma parte estava em uso.
        const ficou = 20 * MB;
        const pulou = 100;
        apagados.push({ codigo: it.codigo, item_pai: null, nome: it.nome, destino: "definitivo", arquivos_apagados: arquivos - pulou, bytes_liberados: it.tamanho_bytes - ficou, bytes_enviados_lixeira: 0, sem_lixeira: false });
        pulados.push({ codigo: it.codigo, item_pai: null, nome: it.nome, motivo: "em_uso", arquivos_pulados: pulou, bytes_nao_apagados: ficou });
        liberados += it.tamanho_bytes - ficou;
      } else if (it.destino === "lixeira") {
        apagados.push({ codigo: it.codigo, item_pai: it.item_pai, nome: it.nome, destino: "lixeira", arquivos_apagados: arquivos, bytes_liberados: 0, bytes_enviados_lixeira: it.tamanho_bytes, sem_lixeira: false });
        lixeira += it.tamanho_bytes;
      } else {
        apagados.push({ codigo: it.codigo, item_pai: it.item_pai, nome: it.nome, destino: "definitivo", arquivos_apagados: arquivos, bytes_liberados: it.tamanho_bytes, bytes_enviados_lixeira: 0, sem_lixeira: false });
        liberados += it.tamanho_bytes;
      }
      emitir("em_andamento", it.codigo, i + 1);
    }
    for (const sp of p.itens.filter((i) => i.sera_pulado !== null)) {
      pulados.push({ codigo: sp.codigo, item_pai: sp.item_pai, nome: sp.nome, motivo: sp.sera_pulado!, arquivos_pulados: acharUnidade(analise, sp.codigo)?.sub?.quantidade_arquivos ?? 0, bytes_nao_apagados: sp.tamanho_bytes });
    }
    const fim = agora();
    const resultado: ResultadoLimpeza = {
      limpeza_id: limpezaId,
      analise_id: pedido.analise_id,
      estado: estadoFinal,
      iniciada_em: inicio.toISOString(),
      terminada_em: fim.toISOString(),
      bytes_anunciados: p.bytes_total,
      bytes_liberados: apagados.reduce((s, a) => s + a.bytes_liberados, 0),
      bytes_enviados_lixeira: apagados.reduce((s, a) => s + a.bytes_enviados_lixeira, 0),
      bytes_nao_apagados:
        pulados.reduce((s, x) => s + x.bytes_nao_apagados, 0) + erros.reduce((s, x) => s + x.bytes_nao_apagados, 0),
      apagados,
      pulados,
      erros,
    };
    resultados.set(limpezaId, resultado);
    historicoLista.unshift({
      limpeza_id: limpezaId,
      estado: estadoFinal,
      iniciada_em: resultado.iniciada_em,
      terminada_em: resultado.terminada_em,
      bytes_liberados: resultado.bytes_liberados,
      bytes_enviados_lixeira: resultado.bytes_enviados_lixeira,
      itens_apagados: apagados.length,
      itens_pulados: pulados.length,
      itens_com_erro: erros.length,
      itens_sem_lixeira: apagados.filter((a) => a.sem_lixeira).length,
    });
    atual = null;
    emitir(estadoFinal, null, itens.length);
  }

  const motor: MotorExemplo = {
    ehExemplo: true,
    get cenario() {
      return cenario;
    },
    set cenario(c: Cenario) {
      cenario = c;
      atualizando = false;
    },
    definirCenario(c) {
      cenario = c;
      atualizando = false;
    },
    async iniciarAnalise() {
      if (atualizando) throw erro("atualizacao_em_andamento");
      if (atual !== null) throw erro("ja_existe_operacao_em_andamento");
      const id = novoId("analise");
      analises.set(id, montarAnalise(id));
      atual = { operacao_id: id, tipo: "analise", estado: "em_andamento", analise_id: id };
      cancelaPedido = false;
      void rodarAnalise(id);
      return { analise_id: id };
    },
    async resultadoAnalise(id) {
      return pegarAnalise(id);
    },
    async verificarItem(id, codigo) {
      const a = pegarAnalise(id);
      const u = acharUnidade(a, codigo);
      if (!u) throw erro("item_desconhecido", codigo);
      // No exemplo, o navegador "fecha" na hora e o item volta a ficar livre.
      if (u.item.codigo === "cache_navegador" && u.item.bloqueio !== null) {
        const livre: Item = { ...u.item, estado: "disponivel", bloqueio: null };
        a.itens = a.itens.map((i) => (i.codigo === livre.codigo ? livre : i));
        return livre;
      }
      return u.item;
    },
    async previaLimpeza(pedido) {
      const p = calcular(pedido);
      const previa_id = novoId("previa");
      const codigos = p.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo);
      previas.set(pedido.analise_id, { id: previa_id, codigos: codigos.sort().join() });
      return { ...p, previa_id };
    },
    async limpar(pedido) {
      pegarAnalise(pedido.analise_id);
      if (pedido.codigos.length === 0) throw erro("nenhum_item_selecionado");
      if (!pedido.confirmacao.confirmado) throw erro("confirmacao_ausente");
      const p = calcular({ analise_id: pedido.analise_id, codigos: pedido.codigos });
      if (cenario === "lista_mudou" && !mudaram.has(pedido.analise_id)) {
        mudaram.add(pedido.analise_id);
        previas.delete(pedido.analise_id);
      }
      // Recusado aqui, nada é apagado e a análise continua valendo.
      const escolhidos = [...new Set(pedido.codigos)].map((c) => acharUnidade(pegarAnalise(pedido.analise_id), c)!);
      const selecionado = escolhidos.reduce((s, u) => s + (u.sub?.tamanho_bytes ?? u.item.tamanho_bytes), 0);
      if (pedido.confirmacao.bytes_exibidos !== selecionado) throw erro("confirmacao_divergente");
      if (usadas.has(pedido.analise_id)) throw erro("analise_ja_usada");
      const vista = previas.get(pedido.analise_id);
      if (vista?.id !== pedido.previa_id || vista?.codigos !== [...pedido.codigos].sort().join() || pedido.confirmacao.bytes_exibidos !== p.bytes_total) {
        throw erro("previa_invalida");
      }
      if (atualizando) throw erro("atualizacao_em_andamento");
      if (atual !== null) throw erro("ja_existe_operacao_em_andamento");
      usadas.add(pedido.analise_id);
      previas.delete(pedido.analise_id);
      const id = novoId("limpeza");
      atual = { operacao_id: id, tipo: "limpeza", estado: "em_andamento", analise_id: pedido.analise_id };
      cancelaPedido = false;
      void rodarLimpeza(id, pedido, p);
      return { limpeza_id: id };
    },
    async resultadoLimpeza(id) {
      const r = resultados.get(id);
      if (r) return r;
      throw erro(atual?.tipo === "limpeza" && atual.operacao_id === id ? "limpeza_em_andamento" : "operacao_nao_encontrada");
    },
    async cancelar(id) {
      if (atual?.operacao_id !== id) {
        const fim = resultados.get(id)?.estado ?? semResultado.get(id) ?? (analises.has(id) ? "concluida" : undefined);
        if (!fim) throw erro("operacao_nao_encontrada");
        return { operacao_id: id, estado: fim };
      }
      cancelaPedido = true;
      atual = { ...atual, estado: "cancelando" };
      return { operacao_id: id, estado: "cancelando" };
    },
    async operacaoAtual() {
      return atual;
    },
    async historico(pedido): Promise<PaginaHistorico> {
      const por = pedido.por_pagina ?? 20;
      const paginas = Math.ceil(historicoLista.length / por);
      // Mesmas recusas do motor: a primeira página é a 1.
      if (pedido.pagina === 0 || por === 0 || por > 100 || pedido.pagina > Math.max(1, paginas)) throw erro("pagina_invalida");
      const inicio = (pedido.pagina - 1) * por;
      return {
        pagina: pedido.pagina,
        por_pagina: por,
        total: historicoLista.length,
        total_paginas: paginas,
        limpezas: historicoLista.slice(inicio, inicio + por),
      };
    },
    async avisoSemanal(config: ConfigAvisoSemanal) {
      const fora = (v: number, max: number) => !Number.isInteger(v) || v < 0 || v > max;
      if (fora(config.hora, 23) || fora(config.minuto, 59)) throw erro("configuracao_invalida");
      aviso = {
        config,
        agendamento_ativo: config.ligado,
        proxima_execucao: config.ligado ? proximaExecucao(config, agora()) : null,
        ultimo_resultado: aviso.ultimo_resultado,
      };
      return aviso;
    },
    async lerAvisoSemanal() {
      return aviso;
    },
    async abertoPeloAviso() {
      return false;
    },
    async executarAcaoItem() {
      // O motor real ainda não abre nada por aqui.
      throw erro("nao_implementado");
    },
    async religarHibernacao() {
      // No exemplo, não liga nada. Com a permissão negada, o motor real responde assim.
      if (atualizando) throw erro("atualizacao_em_andamento");
      if (cenario === "admin_negado") throw erro("admin_negado");
      if (cenario === "resultado_incerto") throw erro("resultado_incerto");
    },
    async ouvirProgressoAnalise(cb) {
      ouvintesAnalise.add(cb);
      return () => void ouvintesAnalise.delete(cb);
    },
    async ouvirProgressoLimpeza(cb) {
      ouvintesLimpeza.add(cb);
      return () => void ouvintesLimpeza.delete(cb);
    },
    async ouvirAbertoPeloAviso(cb) {
      ouvintesAviso.add(cb);
      return () => void ouvintesAviso.delete(cb);
    },
    // Versões e novidades inventadas. Nada é baixado nem instalado.
    async procurarAtualizacao() {
      await espera(passoMs);
      const versao_atual = "2.0.1";
      const versao_nova = outraVersao && cenario === "atualizacao_mudou" ? "2.2.0" : "2.1.0";
      if (cenario === "atualizacao_sem_internet") return { situacao: "erro", versao_atual };
      if (!cenario.startsWith("atualizacao")) return { situacao: "em_dia", versao_atual };
      return {
        situacao: "disponivel",
        versao_atual,
        versao_nova,
        novidades:
          "Novidades de exemplo:\n- A análise ficou mais rápida.\n- O histórico mostra o total por mês.\n- Correções de texto.",
      };
    },
    async instalarAtualizacao(versao) {
      if (atualizando) throw erro("atualizacao_em_andamento");
      if (atual !== null) throw erro("atualizacao_bloqueada_por_operacao");
      if (!cenario.startsWith("atualizacao") || cenario === "atualizacao_sem_internet") throw erro("atualizacao_indisponivel");
      if (cenario === "atualizacao_mudou") outraVersao = true;
      if (versao !== (outraVersao && cenario === "atualizacao_mudou" ? "2.2.0" : "2.1.0")) throw erro("atualizacao_mudou");
      atualizando = true;
      const total = 30 * MB;
      for (let i = 1; i <= 6; i++) {
        await espera(passoMs);
        for (const o of ouvintesAtualizacao) o({ baixado: (total / 6) * i, total });
      }
      await espera(passoMs);
      if (cenario === "atualizacao_negada") {
        atualizando = false;
        throw erro("admin_negado");
      }
    },
    async ouvirProgressoAtualizacao(cb) {
      ouvintesAtualizacao.add(cb);
      return () => void ouvintesAtualizacao.delete(cb);
    },
    simularAbertoPeloAviso() {
      for (const o of [...ouvintesAviso]) o();
    },
  };
  return motor;
}

const DIA_INDEX: Record<ConfigAvisoSemanal["dia"], number> = {
  domingo: 0,
  segunda: 1,
  terca: 2,
  quarta: 3,
  quinta: 4,
  sexta: 5,
  sabado: 6,
};

function proximaExecucao(config: ConfigAvisoSemanal, de: Date): string {
  const alvo = new Date(de);
  alvo.setHours(config.hora, config.minuto, 0, 0);
  let dias = (DIA_INDEX[config.dia] - alvo.getDay() + 7) % 7;
  if (dias === 0 && alvo.getTime() <= de.getTime()) dias = 7;
  alvo.setDate(alvo.getDate() + dias);
  return alvo.toISOString();
}

function historicoInicial(): ResumoLimpeza[] {
  return [
    {
      limpeza_id: "limpeza_exemplo_antiga_2",
      estado: "concluida",
      iniciada_em: "2026-12-14T13:00:00Z",
      terminada_em: "2026-12-14T13:02:00Z",
      bytes_liberados: 3_100 * MB,
      bytes_enviados_lixeira: 0,
      itens_apagados: 5,
      itens_pulados: 1,
      itens_com_erro: 0,
      itens_sem_lixeira: 0,
    },
    {
      limpeza_id: "limpeza_exemplo_antiga_1",
      estado: "cancelada",
      iniciada_em: "2026-12-01T21:10:00Z",
      terminada_em: "2026-12-01T21:11:00Z",
      bytes_liberados: 1 * GB,
      bytes_enviados_lixeira: 850 * MB,
      itens_apagados: 2,
      itens_pulados: 3,
      itens_com_erro: 0,
      itens_sem_lixeira: 0,
    },
  ];
}

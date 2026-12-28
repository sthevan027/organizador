// Textos em português simples. O motor manda códigos; a tela traduz aqui.
import type {
  CodigoBloqueio,
  CodigoErro,
  Destino,
  DiaSemana,
  Grupo,
  Item,
  MotivoListagem,
  MotivoPulo,
} from "./contrato";
import { formatarMesAno } from "./formato";

export const TITULO_GRUPO: Record<Grupo, string> = {
  seguro: "Seguro",
  voce_decide: "Você decide",
  so_para_saber: "Só para saber",
};

export const DESCRICAO_GRUPO: Record<Grupo, string> = {
  seguro: "Arquivos temporários com mais de 7 dias e relatórios de erro com mais de 30 dias.",
  voce_decide: "Dá para limpar, mas veja antes. Nada vem marcado.",
  so_para_saber: "Programas e pastas grandes. Nós não desinstalamos nada.",
};

export const ORDEM_GRUPOS: readonly Grupo[] = ["seguro", "voce_decide", "so_para_saber"];

export const TEXTO_BLOQUEIO: Record<CodigoBloqueio, string> = {
  navegador_aberto: "Feche o navegador para limpar o cache.",
  programa_em_uso: "O programa está aberto. Feche e verifique de novo.",
  sem_permissao: "Sem permissão para mexer neste item.",
  admin_negado: "A permissão de administrador foi negada.",
};

export const TEXTO_PULO: Record<MotivoPulo, string> = {
  em_uso: "Em uso por outro programa. Feche e tente de novo.",
  recente: "Arquivo recente: pulamos por segurança.",
  atalho_para_fora: "É um atalho para outro lugar: pulamos por segurança.",
  mudou_desde_analise: "Mudou depois da análise. Analise de novo.",
  sem_permissao: "Sem permissão para apagar.",
  admin_negado: "Permissão de administrador negada.",
  navegador_aberto: "Navegador aberto. Feche e tente de novo.",
  cancelado: "Você parou a limpeza antes de chegar aqui.",
  nao_eh_de_projeto: "Não parece ser de um projeto: pulamos por segurança.",
  ja_nao_existe: "Já não estava mais lá: nada a fazer.",
  lixeira_recusou: "O Windows não aceitou mandar para a Lixeira. O item ficou onde estava.",
  nao_cabe_na_lixeira:
    "Grande demais para a Lixeira. Não apagamos para não perder o item. Ele ficou onde estava.",
  resultado_incerto:
    "Não conseguimos confirmar. A operação pode ter mudado algo ou ainda estar em andamento.",
};

export const TEXTO_APAGADO_SEM_LIXEIRA =
  "O Windows apagou este item sem passar pela Lixeira. Não dá para recuperar pela Lixeira.";

export const TEXTO_MOTIVO_LISTAGEM: Record<MotivoListagem, string> = {
  mais_de_7_dias: "Tem mais de 7 dias.",
  mais_de_30_dias: "Tem mais de 30 dias.",
  sem_uso_ha_90_dias: "Sem registro de uso nos últimos 90 dias, segundo o Windows.",
  projeto_parado_ha_60_dias: "Projeto sem alterações há mais de 60 dias.",
  programa_nao_encontrado: "Não achamos o programa instalado.",
  pasta_de_compilacao: "Pasta gerada ao compilar. Pode ser refeita.",
  cache_refeito_sozinho: "O programa refaz sozinho quando precisar.",
  maior_programa_instalado: "Um dos maiores programas instalados.",
  pasta_grande: "Ocupa bastante espaço.",
};

const RECUSADO = "Pedido recusado por segurança.";

export const TEXTO_ERRO: Record<CodigoErro, string> = {
  analise_nao_encontrada: "Não achamos essa análise. Analise de novo.",
  analise_expirada: "Essa análise ficou velha. Analise de novo antes de limpar.",
  analise_em_andamento: "A análise ainda está em andamento.",
  analise_ja_usada: "Essa análise já foi usada em uma limpeza. Analise de novo.",
  operacao_nao_encontrada: "Não achamos essa operação.",
  operacao_cancelada: "A operação foi cancelada.",
  ja_existe_operacao_em_andamento: "Já tem uma análise ou limpeza em andamento.",
  limpeza_em_andamento: "A limpeza ainda está em andamento. Espere terminar para ver o resultado.",
  nenhum_item_selecionado: "Marque pelo menos um item.",
  confirmacao_ausente: RECUSADO,
  confirmacao_divergente: "O total mudou. Volte e confira a lista de novo.",
  previa_invalida: "A lista mudou. Confira de novo antes de limpar.",
  item_desconhecido: RECUSADO,
  item_nao_limpavel: RECUSADO,
  item_tem_sub_itens: RECUSADO,
  item_bloqueado: "Esse item está bloqueado. Feche o programa e verifique de novo.",
  acao_nao_permitida: RECUSADO,
  admin_negado: "Você não deu permissão ao Windows.",
  resultado_incerto: "Não conseguimos confirmar se o Windows concluiu.",
  sem_permissao: "Sem permissão para ler ou mexer nesse local.",
  disco_ausente: "Não achamos o disco.",
  historico_indisponivel: "Não conseguimos ler o histórico agora.",
  pagina_invalida: "Essa página do histórico não existe.",
  configuracao_invalida: "Dia ou hora inválidos para o aviso semanal.",
  agendamento_falhou: "Não conseguimos criar o agendamento no Windows.",
  nao_implementado: "Esta parte do motor ainda não existe nesta versão.",
  atualizacao_bloqueada_por_operacao: "Há uma análise, limpeza ou religar da hibernação em andamento. Espere terminar e tente de novo.",
  atualizacao_em_andamento: "Uma atualização está sendo instalada.",
  atualizacao_mudou: "A versão disponível mudou. Nada foi instalado. Procure de novo.",
  atualizacao_indisponivel: "Não deu para baixar a atualização. Confira a internet e procure de novo.",
  atualizacao_recusada: "O arquivo baixado não passou na conferência. Nada foi instalado.",
  interno: "O motor do app não respondeu.",
};

export const NOME_DIA: Record<DiaSemana, string> = {
  segunda: "Segunda",
  terca: "Terça",
  quarta: "Quarta",
  quinta: "Quinta",
  sexta: "Sexta",
  sabado: "Sábado",
  domingo: "Domingo",
};

export const DIAS_NA_ORDEM: readonly DiaSemana[] = [
  "segunda",
  "terca",
  "quarta",
  "quinta",
  "sexta",
  "sabado",
  "domingo",
];

export const TEXTO_DESTINO: Record<Destino, { selo: string; longo: string }> = {
  definitivo: { selo: "sem volta", longo: "Apagado de vez. Não dá para recuperar." },
  lixeira: {
    selo: "tem volta",
    longo: "Vai para a Lixeira. Dá para recuperar, mas só libera espaço quando você esvaziar a Lixeira.",
  },
};

/** Avisos próprios de itens que pedem mais cuidado (pelo código fixo do motor). */
export const AVISO_POR_CODIGO: Record<string, string> = {
  hibernacao:
    "Apagar o arquivo de hibernação desliga a hibernação e a inicialização rápida. Dá para ligar de novo aqui no app, no botão Religar hibernação.",
  componentes_windows:
    "Usa a ferramenta oficial do Windows. Pode demorar bastante e não tem volta.",
};

/** Passos que usam o ajudante do Windows com permissão de administrador: não param no meio. */
export const ITENS_COM_AJUDANTE: readonly string[] = ["hibernacao", "componentes_windows", "temporarios_windows"];

export const TEXTO_PASSO_COM_ADMIN =
  "Este passo usa a permissão do Windows e não para no meio. Cancelar vale para depois deste passo.";

/** Nome amigável do passo da análise (o motor manda só o código). */
const NOME_ETAPA: Record<string, string> = {
  temporarios_usuario: "arquivos temporários",
  relatorios_erro: "relatórios de erro",
  cache_navegador: "cache do navegador",
  cache_chrome: "cache do Chrome",
  cache_edge: "cache do Edge",
  cache_firefox: "cache do Firefox",
  cache_npm: "cache do npm",
  cache_yarn: "cache do Yarn",
  cache_pip: "cache do pip",
  cache_nuget: "cache do NuGet",
  cache_cargo: "cache do Cargo",
  temporarios_windows: "arquivos temporários do Windows",
  pastas_compilacao: "pastas de compilação",
  node_modules_parados: "pastas de projetos parados",
  lixeira: "Lixeira",
  hibernacao: "arquivo de hibernação",
  downloads_antigos: "downloads antigos",
  restos_programas: "possíveis restos de programas",
  componentes_windows: "componentes do Windows",
  programas_grandes: "programas grandes",
};

export function nomeDaEtapa(codigo: string | null): string {
  if (codigo === null) return "preparando";
  return NOME_ETAPA[codigo] ?? "mais um local da lista";
}

export function textoErro(codigo: CodigoErro | null): string {
  return (codigo && TEXTO_ERRO[codigo]) || TEXTO_ERRO.interno;
}

/** Data de uso sem nunca afirmar que algo "não é usado". */
export function textoUltimoUso(item: Pick<Item, "ultimo_uso" | "ultimo_uso_confiavel">, fuso?: string): string {
  if (item.ultimo_uso === null) return "O Windows não guardou essa data.";
  const data = formatarMesAno(item.ultimo_uso, fuso);
  return item.ultimo_uso_confiavel
    ? `Última vez aberto segundo o Windows: ${data}. Essa data nem sempre é exata.`
    : `Data do Windows: ${data}. Ela pode estar errada.`;
}

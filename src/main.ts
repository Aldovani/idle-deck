import "@fontsource-variable/inter";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  createElement,
  ArrowUp,
  Bell,
  BellOff,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Columns2,
  Columns3,
  Columns4,
  Cpu,
  Download,
  GripVertical,
  Info,
  Keyboard,
  LayoutGrid,
  MemoryStick,
  Minus,
  Moon,
  PanelLeft,
  Pause,
  Play,
  Plus,
  RotateCw,
  Rows3,
  Settings as SettingsIcon,
  Smartphone,
  User,
  Volume2,
  VolumeX,
  X,
} from "lucide";

type Account = {
  id: string;
  name: string;
  url: string;
  muted: boolean;
  zoom: number;
  reload_hours: number;
  paused: boolean;
  /** "" (esperar o ↻), "4h" ou "23:30". */
  retake: string;
  /** Recarregar acima de tantos MB (0 = sem limite). */
  reload_mem_mb: number;
  /** Pausa programada: "" ou "23:00-07:00". */
  pause_at: string;
  /** Fora de vista, no máximo tantos quadros/s (0 = rodar normal). */
  economia: number;
};
type Settings = { notifications: boolean; layout: string; celular: string; resumo_hora: string };

/** Níveis de zoom oferecidos pelos botões − e +. */
const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];
type Status =
  | "loading"
  | "ok"
  | "retrying"
  | "crashed"
  | "frozen"
  | "waiting"
  | "taken"
  | "blocked"
  | "login"
  | "paused";
type StatusEvent = { id: string; status: Status; detail: string | null };
/** Memória (bytes) e CPU (% de um núcleo) de uma conta; só vem no Linux. */
type Usage = { id: string; mem: number; cpu: number | null };

const STATUS_LABEL: Record<Status, string> = {
  loading: "Carregando",
  ok: "Rodando",
  retrying: "Sem conexão, tentando de novo",
  crashed: "Caiu, recarregando",
  frozen: "Travou, recarregando",
  waiting: "O jogo está esperando",
  taken: "Aberta em outro lugar",
  blocked: "Parada por um aviso do jogo",
  login: "Precisa entrar na conta",
  paused: "Pausada (página fechada, sem gastar memória)",
};
/** Cor do texto do status no cartão. */
const STATUS_TONE: Partial<Record<Status, "bad" | "warn">> = {
  taken: "bad",
  blocked: "bad",
  login: "bad",
  retrying: "warn",
  crashed: "warn",
  frozen: "warn",
  waiting: "warn",
};

// ------------------------------------------------------------ ícones

const ICONS = {
  "arrow-up": ArrowUp,
  bell: Bell,
  "bell-off": BellOff,
  check: Check,
  "chevron-down": ChevronDown,
  "chevron-right": ChevronRight,
  clock: Clock,
  "columns-2": Columns2,
  "columns-3": Columns3,
  "columns-4": Columns4,
  cpu: Cpu,
  download: Download,
  "grip-vertical": GripVertical,
  info: Info,
  keyboard: Keyboard,
  "layout-grid": LayoutGrid,
  "memory-stick": MemoryStick,
  minus: Minus,
  moon: Moon,
  "panel-left": PanelLeft,
  pause: Pause,
  play: Play,
  plus: Plus,
  "rotate-cw": RotateCw,
  "rows-3": Rows3,
  settings: SettingsIcon,
  smartphone: Smartphone,
  user: User,
  "volume-2": Volume2,
  "volume-x": VolumeX,
  x: X,
};
type IconName = keyof typeof ICONS;

function icon(name: IconName, size = 14): SVGElement {
  return createElement(ICONS[name], { width: size, height: size, "stroke-width": 1.5, class: "lucide" });
}

// Ícones fixos do HTML: <i data-icon="nome" data-size="16">.
for (const el of document.querySelectorAll<HTMLElement>("i[data-icon]")) {
  const svg = icon(el.dataset.icon as IconName, Number(el.dataset.size) || 14);
  for (const c of el.classList) svg.classList.add(c);
  el.replaceWith(svg);
}

// Dicas dos campos dos painéis: viram um ⓘ ao lado do rótulo.
for (const rotulo of document.querySelectorAll<HTMLElement>(".campo .rotulo")) {
  const campo = rotulo.closest<HTMLElement>(".campo")!;
  const dica = rotulo.dataset.ajuda ?? campo.title;
  if (!dica) continue;
  campo.removeAttribute("title");
  const i = document.createElement("span");
  i.className = "ajuda-i";
  i.title = dica;
  i.append(icon("info", 12));
  rotulo.append(i);
}

// ------------------------------------------------------------ elementos

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const cardsEl = $<HTMLDivElement>("chips");
const lateralEl = $<HTMLElement>("lateral");
const painelEl = $<HTMLElement>("painel");
const barraEl = $<HTMLElement>("barra");
const contasQtd = $<HTMLSpanElement>("contas-qtd");
const form = $<HTMLFormElement>("add-form");
const nameInput = $<HTMLInputElement>("add-name");
const urlInput = $<HTMLInputElement>("add-url");
const addBtn = $<HTMLButtonElement>("add-btn");
const gridBtn = $<HTMLButtonElement>("grid-btn");
const editForm = $<HTMLFormElement>("edit-form");
const editName = $<HTMLInputElement>("edit-name");
const editReload = $<HTMLSelectElement>("edit-reload");
const editRetake = $<HTMLSelectElement>("edit-retake");
const editRetakeAt = $<HTMLInputElement>("edit-retake-at");
const editMem = $<HTMLSelectElement>("edit-mem");
const editEconomia = $<HTMLSelectElement>("edit-economia");
const editPause = $<HTMLSelectElement>("edit-pause");
const editPauseTimes = $<HTMLSpanElement>("edit-pause-times");
const editPauseDe = $<HTMLInputElement>("edit-pause-de");
const editPauseAte = $<HTMLInputElement>("edit-pause-ate");
const editTitle = $<HTMLHeadingElement>("edit-title");
const editQuedas = $<HTMLOListElement>("edit-quedas");
const editDispTexto = $<HTMLSpanElement>("edit-disp-texto");
const editDispFaixa = $<HTMLDivElement>("edit-disp-faixa");
const notifyBtn = $<HTMLButtonElement>("notify-btn");
const avisosForm = $<HTMLFormElement>("avisos-form");
const avisosPc = $<HTMLInputElement>("avisos-pc");
const avisosCelular = $<HTMLInputElement>("avisos-celular");
const avisosTestar = $<HTMLButtonElement>("avisos-testar");
const avisosResultado = $<HTMLSpanElement>("avisos-resultado");
const avisosResumo = $<HTMLSelectElement>("avisos-resumo");
const avisosResumoHora = $<HTMLInputElement>("avisos-resumo-hora");
const avisosResumoAgora = $<HTMLButtonElement>("avisos-resumo-agora");
const muteAllBtn = $<HTMLButtonElement>("mute-all-btn");
const reloadAllBtn = $<HTMLButtonElement>("reload-all-btn");
const updateBtn = $<HTMLButtonElement>("update-btn");
const layoutSel = $<HTMLSelectElement>("layout-sel");
const layoutWrap = $<HTMLLabelElement>("layout-wrap");
const totalEl = $<HTMLSpanElement>("total");
const totalMem = $<HTMLSpanElement>("total-mem");
const totalCpu = $<HTMLSpanElement>("total-cpu");
const totalSep = $<HTMLSpanElement>("total-sep");
const errorEl = $<HTMLParagraphElement>("error");
const emptyEl = $<HTMLElement>("empty");
const atalhosArraste = $<HTMLParagraphElement>("atalhos-arraste");

let accounts: Account[] = [];
const statuses = new Map<string, StatusEvent>();
const usage = new Map<string, Usage>();
let focused: string | null = null;
let confirmingRemove: string | null = null;
let errorTimer: number | undefined;
let settings: Settings = { notifications: true, layout: "auto", celular: "", resumo_hora: "" };
/** Painel aberto à direita (um por vez). */
let painel: "edit" | "avisos" | "add" | null = null;
/** Conta sendo editada no painel. */
let editing: Account | null = null;

// ------------------------------------------------------------ atalhos (barra lateral)

const isMac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
const MOD = isMac ? "⌘" : "Ctrl";
for (const el of document.querySelectorAll<HTMLElement>("kbd.mod")) el.textContent = MOD;
gridBtn.title = `Voltar para a grade (${MOD}+0)`;
reloadAllBtn.title = `Recarregar todas (${MOD}+Shift+R)`;

const ATALHOS: [string[], string][] = [
  [[MOD, "1…9"], "expande a conta"],
  [[MOD, "0"], "volta para a grade"],
  [["F5"], `recarrega a conta (ou ${MOD}+R)`],
  [[MOD, "⇧", "R"], "recarrega todas"],
  [["F11"], "tela cheia"],
];
$<HTMLUListElement>("atalhos-lista").replaceChildren(
  ...ATALHOS.map(([teclas, texto]) => {
    const li = document.createElement("li");
    for (const t of teclas) {
      const k = document.createElement("kbd");
      k.textContent = t;
      li.append(k);
    }
    const s = document.createElement("span");
    s.textContent = texto;
    li.append(s);
    return li;
  }),
);

// ------------------------------------------------------------ utilidades

function showError(msg: string) {
  errorEl.textContent = "⚠ " + msg;
  errorEl.title = msg + "\n(clique para fechar)";
  errorEl.hidden = false;
  clearTimeout(errorTimer);
  errorTimer = window.setTimeout(() => (errorEl.hidden = true), 5000);
}
errorEl.addEventListener("click", () => (errorEl.hidden = true));

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    showError(String(e));
    return undefined;
  }
}

function button(content: string | Node, title: string, onClick: () => void, cls = "") {
  const b = document.createElement("button");
  b.type = "button";
  b.append(content);
  b.title = title;
  if (cls) b.className = cls;
  b.addEventListener("click", onClick);
  return b;
}

/** Próximo nível de zoom na direção `dir` (-1 ou +1). */
function stepZoom(current: number, dir: -1 | 1): number {
  if (dir > 0) return ZOOM_STEPS.find((z) => z > current + 0.001) ?? ZOOM_STEPS.at(-1)!;
  return [...ZOOM_STEPS].reverse().find((z) => z < current - 0.001) ?? ZOOM_STEPS[0];
}

async function setZoom(acc: Account, zoom: number) {
  const applied = await call<number>("set_zoom", { id: acc.id, zoom });
  if (applied !== undefined) {
    acc.zoom = applied;
    render();
  }
}

function renderNotifyBtn() {
  const celular = settings.celular !== "";
  notifyBtn.replaceChildren(icon(settings.notifications ? "bell" : "bell-off", 15));
  if (celular) {
    const cel = icon("smartphone", 13);
    cel.classList.add("celular");
    notifyBtn.append(cel);
  }
  notifyBtn.classList.toggle("off", !settings.notifications && !celular);
  notifyBtn.title =
    (settings.notifications ? "Notificações ligadas neste computador" : "Notificações desligadas neste computador") +
    (celular ? "\nAvisos também no celular" : "") +
    (celular && settings.resumo_hora ? `\nResumo diário às ${settings.resumo_hora}` : "") +
    "\nClique para configurar os avisos";
}

async function setFocus(id: string | null) {
  focused = id;
  await call("set_focus_account", { id });
  render();
}

function retakeLabel(retake: string) {
  if (retake.includes(":")) return `às ${retake}`;
  const h = parseInt(retake);
  return `após ${h} ${h === 1 ? "hora" : "horas"}`;
}

// ------------------------------------------------------------ espaço das contas

/**
 * Conta ao Rust quanto da janela a interface ocupa (barra lateral, painel aberto
 * e barra de baixo); as contas ficam no que sobra.
 */
let chromeAtual = "";
function syncChrome() {
  const chrome = {
    left: lateralEl.offsetWidth,
    right: painelEl.hidden ? 0 : painelEl.offsetWidth,
    bottom: barraEl.offsetHeight,
  };
  const chave = JSON.stringify(chrome);
  if (chave === chromeAtual) return;
  chromeAtual = chave;
  call("set_chrome", chrome).then((r) => {
    if (r === undefined) chromeAtual = ""; // tenta de novo no próximo render
  });
}
window.addEventListener("resize", syncChrome);

// ------------------------------------------------------------ painel à direita

function abrirPainel(p: "edit" | "avisos" | "add") {
  if (p !== "edit") editing = null;
  painel = p;
  render();
}

function fecharPainel() {
  painel = null;
  editing = null;
  render();
}

for (const b of painelEl.querySelectorAll<HTMLButtonElement>(".fechar")) b.addEventListener("click", fecharPainel);
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && painel) fecharPainel();
});

// ------------------------------------------------------------ editar conta

editPause.addEventListener("change", () => {
  editPauseTimes.hidden = editPause.value !== "on";
  if (!editPauseTimes.hidden) editPauseDe.focus();
});

editRetake.addEventListener("change", () => {
  editRetakeAt.hidden = editRetake.value !== "at";
  if (!editRetakeAt.hidden) editRetakeAt.focus();
});

type Queda = { inicio: number; fim: number | null; status: Status; detalhe: string | null };
/** Quedas de cada conta nas últimas 24 h (para a dica do nome). */
let quedas24 = new Map<string, number>();
/** Fração do tempo no ar nas últimas 24 h (para a dica do nome). */
let noAr24 = new Map<string, number>();
let quedasTimer: number | undefined;

function refreshQuedas() {
  clearTimeout(quedasTimer);
  quedasTimer = window.setTimeout(async () => {
    const [q, d] = await Promise.all([
      call<Record<string, number>>("quedas_24h"),
      call<Record<string, number>>("disponibilidade_24h"),
    ]);
    quedas24 = new Map(Object.entries(q ?? {}));
    noAr24 = new Map(Object.entries(d ?? {}));
    render();
  }, 1000);
}
// A disponibilidade muda com o tempo, mesmo sem mudança de status.
setInterval(refreshQuedas, 60_000);

/** "99,3%": nunca arredonda para 100% se houve tempo fora. */
function formatNoAr(fracao: number) {
  if (fracao >= 1) return "100%";
  const v = Math.min(99.9, Math.floor(fracao * 1000) / 10);
  return `${v.toLocaleString("pt-BR", { maximumFractionDigits: 1 })}%`;
}

type Hora = { h: number; ligada: number; fora: number };
type Disp = { horas: Hora[]; ligada_24h: number; fora_24h: number; ligada_7d: number; fora_7d: number };

async function loadDisponibilidade(acc: Account) {
  const d = await call<Disp>("disponibilidade", { id: acc.id });
  if (!d || editing?.id !== acc.id) return;
  const trecho = (ligada: number, fora: number, quando: string) =>
    `${formatNoAr(1 - fora / ligada)} ${quando}` + (fora ? ` (fora ${formatDur(fora * 1000)})` : "");
  editDispTexto.textContent =
    d.ligada_7d === 0
      ? "Ainda sem dados: mede enquanto a conta está aberta."
      : [
          d.ligada_24h ? trecho(d.ligada_24h, d.fora_24h, "nas últimas 24 h") : null,
          d.ligada_7d > d.ligada_24h ? trecho(d.ligada_7d, d.fora_7d, "em 7 dias") : null,
        ]
          .filter(Boolean)
          .join(" · ");
  editDispFaixa.replaceChildren(
    ...d.horas.map((x) => {
      const cel = document.createElement("span");
      const de = new Date(x.h * 3600_000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
      const fracao = x.ligada ? x.fora / x.ligada : 0;
      cel.className = !x.ligada ? "sem" : x.fora === 0 ? "ok" : fracao < 0.1 ? "pouco" : "muito";
      cel.title = !x.ligada
        ? `${de}: conta fechada`
        : `${de}: aberta ${formatDur(x.ligada * 1000)}` + (x.fora ? `, fora ${formatDur(x.fora * 1000)}` : ", sem quedas");
      return cel;
    }),
  );
}

function formatDur(ms: number) {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s} s`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h} h ${m % 60} min` : `${h} h`;
}

function formatQuando(ms: number) {
  const d = new Date(ms);
  const hm = d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
  const hoje = new Date();
  if (d.toDateString() === hoje.toDateString()) return `hoje ${hm}`;
  const ontem = new Date(hoje.getTime() - 86400000);
  if (d.toDateString() === ontem.toDateString()) return `ontem ${hm}`;
  return `${d.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" })} ${hm}`;
}

async function loadHistorico(acc: Account) {
  const list = (await call<Queda[]>("historico", { id: acc.id })) ?? [];
  if (editing?.id !== acc.id) return;
  if (list.length === 0) {
    const li = document.createElement("li");
    li.className = "vazio";
    li.textContent = "Nenhuma queda registrada.";
    editQuedas.replaceChildren(li);
  } else {
    editQuedas.replaceChildren(
      ...list.map((q) => {
        const li = document.createElement("li");
        const dot = document.createElement("span");
        dot.className = "dot " + q.status;
        const quando = document.createElement("span");
        quando.className = "quando";
        quando.textContent = formatQuando(q.inicio);
        const motivo = document.createElement("span");
        motivo.className = "motivo";
        motivo.textContent = (STATUS_LABEL[q.status] ?? q.status) + (q.detalhe ? `: ${q.detalhe}` : "");
        motivo.title = motivo.textContent;
        const dur = document.createElement("span");
        dur.className = "dur";
        dur.textContent = q.fim === null ? "ainda fora" : formatDur(q.fim - q.inicio);
        li.append(dot, quando, motivo, dur);
        return li;
      }),
    );
  }
}

function openEditor(acc: Account) {
  resetSair();
  editing = acc;
  editName.value = acc.name;
  editReload.value = String(acc.reload_hours ?? 0);
  const retake = acc.retake ?? "";
  const at = retake.includes(":");
  editRetake.value = at ? "at" : retake;
  editRetakeAt.value = at ? retake : "07:00";
  editRetakeAt.hidden = !at;
  editMem.value = String(acc.reload_mem_mb ?? 0);
  editEconomia.value = String(acc.economia ?? 0);
  const [de, ate] = (acc.pause_at ?? "").split("-");
  editPause.value = ate ? "on" : "";
  editPauseDe.value = de && ate ? de : "23:00";
  editPauseAte.value = ate ?? "07:00";
  editPauseTimes.hidden = !ate;
  editQuedas.replaceChildren();
  editDispTexto.textContent = "";
  editDispFaixa.replaceChildren();
  loadHistorico(acc);
  loadDisponibilidade(acc);
  abrirPainel("edit");
  editForm.querySelector(".conteudo")!.scrollTop = 0;
  editName.focus();
  editName.select();
}

// ------------------------------------------------------------ arrastar cartões

/** Cartão sendo arrastado para mudar a ordem das contas. */
let drag: { id: string; startY: number; card: HTMLElement; moved: boolean; pointerId: number } | null = null;
/** O clique que vem logo depois de soltar não deve expandir a conta. */
let suppressClick = false;

function startDrag(e: PointerEvent, card: HTMLElement, id: string) {
  if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
  drag = { id, startY: e.clientY, card, moved: false, pointerId: e.pointerId };
  e.preventDefault(); // não começa seleção de texto (o clique continua funcionando)
}

cardsEl.addEventListener("pointermove", (e) => {
  if (!drag || e.pointerId !== drag.pointerId) return;
  if (!(e.buttons & 1)) {
    drag = null; // o botão foi solto sem a gente ver
    return;
  }
  if (!drag.moved) {
    if (Math.abs(e.clientY - drag.startY) < 6) return; // ainda é um clique
    drag.moved = true;
    drag.card.classList.add("dragging");
    // Só captura agora: capturar no pointerdown mandaria o clique para o cartão
    // em vez do nome, e clicar no nome deixaria de expandir a conta.
    drag.card.setPointerCapture(e.pointerId);
  }
  const dragged = drag.card;
  const others = [...cardsEl.querySelectorAll<HTMLElement>(".cartao")].filter((c) => c !== dragged);
  const before = others.find((c) => {
    const r = c.getBoundingClientRect();
    return e.clientY < r.top + r.height / 2;
  });
  if ((before ?? null) !== dragged.nextElementSibling) cardsEl.insertBefore(dragged, before ?? null);
});

function endDrag(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointerId) return;
  const d = drag;
  drag = null;
  if (!d.moved) return;
  d.card.classList.remove("dragging");
  window.getSelection()?.removeAllRanges();
  suppressClick = true;
  setTimeout(() => (suppressClick = false), 0);
  const ids = [...cardsEl.querySelectorAll<HTMLElement>(".cartao")].map((c) => c.dataset.id!);
  if (ids.join() !== accounts.map((a) => a.id).join()) {
    const byId = new Map(accounts.map((a) => [a.id, a]));
    accounts = ids.map((id) => byId.get(id)!);
    call("reorder_accounts", { ids }).then((r) => {
      if (r === undefined) refresh(); // falhou: volta para a ordem salva
    });
  }
  render(); // inclui o que chegou durante o arraste (ex.: status de conta)
}

// Na janela: o botão pode ser solto fora da lista de cartões.
window.addEventListener("pointerup", endDrag);
window.addEventListener("pointercancel", endDrag);

// ------------------------------------------------------------ desenho

function render() {
  // Durante o arraste o DOM dos cartões não pode ser refeito; endDrag renderiza.
  if (drag?.moved) return;

  if (painel === "edit" && !editing) painel = null;
  painelEl.hidden = painel === null;
  editForm.hidden = painel !== "edit";
  avisosForm.hidden = painel !== "avisos";
  form.hidden = painel !== "add";
  if (editing) editTitle.textContent = `Editar “${editing.name}”`;

  const n = accounts.length;
  contasQtd.textContent = n ? String(n) : "nenhuma";
  emptyEl.hidden = n > 0;
  cardsEl.hidden = n === 0;
  atalhosArraste.hidden = n < 2;
  gridBtn.hidden = focused === null;
  layoutWrap.hidden = focused !== null || n < 2;
  muteAllBtn.hidden = reloadAllBtn.hidden = n < 2;
  const allMuted = accounts.every((a) => a.muted);
  muteAllBtn.replaceChildren(icon(allMuted ? "volume-2" : "volume-x", 16));
  muteAllBtn.title = allMuted ? "Ativar o som de todas" : "Silenciar todas";

  cardsEl.replaceChildren(...accounts.map(renderCard));
  renderUsage();
  syncChrome();
}

function renderCard(acc: Account, i: number) {
  const st = statuses.get(acc.id);
  const editando = painel === "edit" && editing?.id === acc.id;
  const card = document.createElement("div");
  card.className =
    "cartao" + (focused === acc.id || editando ? " selecionado" : "") + (acc.paused ? " paused" : "");
  card.dataset.id = acc.id;
  card.addEventListener("pointerdown", (e) => startDrag(e, card, acc.id));

  // Linha 1: número (vira a alça de arrastar), status, nome, recarga, uso.
  const l1 = document.createElement("div");
  l1.className = "l1";
  const num = document.createElement("span");
  num.className = "num" + (i < 9 ? "" : " vazio");
  num.title = "Arraste para mudar a ordem";
  const n = document.createElement("span");
  n.className = "n";
  n.textContent = i < 9 ? String(i + 1) : "";
  num.append(n, icon("grip-vertical", 12));

  const dot = document.createElement("span");
  const statusText = acc.paused
    ? STATUS_LABEL.paused
    : st
      ? STATUS_LABEL[st.status] + (st.detail ? `: ${st.detail}` : "")
      : "Iniciando";
  dot.className = "dot " + (acc.paused ? "paused" : (st?.status ?? ""));
  dot.title = statusText;

  const name = document.createElement("span");
  name.className = "name";
  name.textContent = acc.name;
  const hours = acc.reload_hours ?? 0;
  name.title = acc.paused
    ? `${acc.url}\nPausada: clique em ▶ para acordar`
    : `${acc.url}\nClique para expandir` +
      (i < 9 ? ` (${MOD}+${i + 1})` : "") +
      (hours ? `\nRecarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}` : "") +
      (acc.retake ? `\nSe for aberta em outro lugar, volta ${retakeLabel(acc.retake)}` : "") +
      (acc.reload_mem_mb ? `\nRecarrega se passar de ${formatMem(acc.reload_mem_mb * 1024 * 1024)}` : "") +
      (acc.economia ? `\nFora de vista: ${acc.economia} ${acc.economia === 1 ? "quadro" : "quadros"}/s` : "") +
      (acc.pause_at ? `\nDorme das ${acc.pause_at.replace("-", " às ")}` : "") +
      (noAr24.has(acc.id) ? `\nNo ar ${formatNoAr(noAr24.get(acc.id)!)} nas últimas 24 h` : "") +
      (quedas24.get(acc.id)
        ? `\n${quedas24.get(acc.id)} ${quedas24.get(acc.id) === 1 ? "queda" : "quedas"} nas últimas 24 h (veja no ⚙)`
        : "");
  name.addEventListener("click", () => {
    if (!suppressClick && !acc.paused) setFocus(focused === acc.id ? null : acc.id);
  });

  l1.append(num, dot, name);
  if (hours && !acc.paused) {
    const timer = document.createElement("span");
    timer.className = "timer";
    timer.append(icon("clock", 11), `${hours}h`);
    timer.title = `Recarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}`;
    l1.append(timer);
  }
  if (!acc.paused) {
    const use = document.createElement("span");
    use.className = "usage";
    l1.append(use);
  }

  // Linha 2: o status por extenso.
  const l2 = document.createElement("div");
  l2.className = "l2";
  if (acc.paused) {
    l2.textContent = acc.pause_at ? `Pausada · dorme das ${acc.pause_at.replace("-", " às ")}` : STATUS_LABEL.paused;
  } else {
    l2.textContent = st ? STATUS_LABEL[st.status] : "Iniciando";
    const tone = st && STATUS_TONE[st.status];
    if (tone) l2.classList.add(tone);
  }
  l2.title = statusText;

  // Linha 3: zoom e ações.
  const l3 = document.createElement("div");
  l3.className = "l3" + (acc.paused ? " pausada" : "");

  const removing = confirmingRemove === acc.id;
  const removeBtn = button(
    removing ? "Remover?" : icon("x", 15),
    removing ? "Clique de novo para remover a conta e apagar o login" : "Remover conta",
    async () => {
      if (!removing) {
        confirmingRemove = acc.id;
        render();
        setTimeout(() => {
          if (confirmingRemove === acc.id) {
            confirmingRemove = null;
            render();
          }
        }, 3000);
        return;
      }
      confirmingRemove = null;
      await call("remove_account", { id: acc.id });
      if (focused === acc.id) focused = null;
      if (editing?.id === acc.id) fecharPainel();
      await loadSettings();
      refresh();
    },
    removing ? "remover" : "",
  );

  const settingsBtn = button(
    icon("settings", 15),
    "Editar conta (nome, recargas, pausa programada…)",
    () => openEditor(acc),
    editando ? "ativo" : "",
  );
  const pauseBtn = button(
    icon(acc.paused ? "play" : "pause", 15),
    acc.paused
      ? "Acordar a conta (abre a página de novo, já logada)"
      : "Pausar a conta (fecha a página e libera a memória; o login continua salvo)",
    async () => {
      const paused = !acc.paused;
      pauseBtn.disabled = true;
      if ((await call("set_paused", { id: acc.id, paused })) !== undefined) {
        acc.paused = paused;
        if (paused && focused === acc.id) focused = null;
      }
      render();
    },
    acc.paused ? "play" : "",
  );

  if (acc.paused) {
    l3.append(pauseBtn, settingsBtn, removeBtn);
  } else {
    const zoom = acc.zoom ?? 1;
    const zoomEl = document.createElement("span");
    zoomEl.className = "zoom";
    const level = button(`${Math.round(zoom * 100)}%`, "Zoom da página (clique para voltar a 100%)", () =>
      setZoom(acc, 1),
    );
    level.classList.add("level");
    zoomEl.append(
      button(icon("minus", 13), "Diminuir zoom", () => setZoom(acc, stepZoom(zoom, -1))),
      level,
      button(icon("plus", 13), "Aumentar zoom", () => setZoom(acc, stepZoom(zoom, 1))),
    );

    const muteBtn = button(
      icon(acc.muted ? "volume-x" : "volume-2", 15),
      acc.muted ? "Ativar som" : "Silenciar",
      async () => {
        const muted = !acc.muted;
        // Comandos sem retorno resolvem com null; undefined indica erro.
        if ((await call("set_muted", { id: acc.id, muted })) !== undefined) {
          acc.muted = muted;
          render();
        }
      },
      acc.muted ? "ativo" : "",
    );
    const reloadBtn = button(icon("rotate-cw", 14), "Recarregar (F5 com o foco na conta)", () =>
      call("reload_account", { id: acc.id }),
    );
    l3.append(zoomEl, muteBtn, reloadBtn, pauseBtn, settingsBtn, removeBtn);
  }

  card.append(l1, l2, l3);
  return card;
}

function formatMem(bytes: number) {
  const mb = bytes / 1024 / 1024;
  if (mb < 1000) return `${Math.round(mb)} MB`;
  return `${(mb / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} GB`;
}

const formatCpu = (cpu: number) =>
  `${cpu < 10 ? cpu.toLocaleString("pt-BR", { maximumFractionDigits: 1 }) : Math.round(cpu)}%`;

function cpuSpan(cpu: number, texto: string) {
  const s = document.createElement("span");
  s.textContent = texto;
  s.classList.toggle("busy", cpu >= 50);
  return s;
}

/** Atualiza só o uso (cartões e total), sem refazer os cartões (não fecha dicas abertas). */
function renderUsage() {
  const all = [...usage.values()].filter((u) => accounts.some((a) => a.id === u.id && !a.paused));
  const temCpu = all.every((u) => u.cpu !== null);
  const somaMem = all.reduce((s, u) => s + u.mem, 0);
  const somaCpu = all.reduce((s, u) => s + (u.cpu ?? 0), 0);
  const total =
    all.length > 1
      ? `\nTodas as contas: ${formatMem(somaMem)}` + (temCpu ? `, ${formatCpu(somaCpu)} de CPU` : "")
      : "";
  for (const el of cardsEl.querySelectorAll<HTMLElement>(".usage")) {
    const u = usage.get(el.closest<HTMLElement>(".cartao")!.dataset.id!);
    el.hidden = !u;
    if (!u) continue;
    el.replaceChildren(formatMem(u.mem));
    if (u.cpu !== null) el.append(" · ", cpuSpan(u.cpu, formatCpu(u.cpu)));
    el.title =
      `Memória: ${formatMem(u.mem)}` +
      (u.cpu === null ? "" : `\nCPU: ${formatCpu(u.cpu)} de um núcleo`) +
      total +
      "\n(atualiza a cada 5 segundos)";
  }

  // Total na barra de baixo.
  totalEl.hidden = all.length < 2;
  if (!totalEl.hidden) {
    totalMem.textContent = formatMem(somaMem);
    const cpuIcon = totalCpu.previousElementSibling as SVGElement | null;
    totalCpu.hidden = !temCpu;
    if (cpuIcon) cpuIcon.style.display = temCpu ? "" : "none";
    if (temCpu) {
      totalCpu.textContent = `${formatCpu(somaCpu)} de CPU`;
      totalCpu.classList.toggle("busy", all.some((u) => (u.cpu ?? 0) >= 50));
    }
    totalEl.title =
      `Todas as contas abertas: ${formatMem(somaMem)} de memória` +
      (temCpu ? `, ${formatCpu(somaCpu)} de CPU (100% = um núcleo)` : "") +
      "\n(atualiza a cada 5 segundos)";
  }
  totalSep.hidden = totalEl.hidden || muteAllBtn.hidden;
}

// ------------------------------------------------------------ avisos (🔔)

function resultado(msg: string, cls: "" | "ok" | "erro") {
  avisosResultado.textContent = msg;
  avisosResultado.className = "resultado " + cls;
  avisosResultado.hidden = msg === "";
}

notifyBtn.addEventListener("click", () => {
  avisosPc.checked = settings.notifications;
  avisosCelular.value = settings.celular;
  avisosResumo.value = settings.resumo_hora ? "on" : "";
  avisosResumoHora.value = settings.resumo_hora || "08:00";
  avisosResumoHora.hidden = !settings.resumo_hora;
  resultado("", "");
  abrirPainel("avisos");
  avisosForm.querySelector(".conteudo")!.scrollTop = 0;
  avisosCelular.focus();
});

/** Manda algo para o link digitado (ainda não salvo) e mostra se deu certo. */
async function mandarTeste(btn: HTMLButtonElement, cmd: string, enviando: string, ok: string) {
  btn.disabled = true;
  resultado(enviando, "");
  try {
    await invoke(cmd, { celular: avisosCelular.value });
    resultado(ok, "ok");
  } catch (e) {
    resultado(String(e), "erro");
  } finally {
    btn.disabled = false;
  }
}

avisosTestar.addEventListener("click", () =>
  mandarTeste(
    avisosTestar,
    "testar_celular",
    "Mandando uma mensagem de teste…",
    "✓ Mandei uma mensagem de teste. Se chegou no celular, é só salvar.",
  ),
);
avisosResumoAgora.addEventListener("click", () =>
  mandarTeste(avisosResumoAgora, "testar_resumo", "Mandando o resumo…", "✓ Mandei o resumo das contas para o link."),
);
avisosResumo.addEventListener("change", () => {
  avisosResumoHora.hidden = avisosResumo.value !== "on";
  if (!avisosResumoHora.hidden) avisosResumoHora.focus();
});

avisosForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  const resumo = avisosResumo.value === "on" ? avisosResumoHora.value : "";
  if (resumo && !avisosCelular.value.trim()) {
    resultado("O resumo diário vai para o celular: cole o link acima primeiro.", "erro");
    return;
  }
  const novo = { notifications: avisosPc.checked, celular: avisosCelular.value.trim(), resumo_hora: resumo };
  try {
    await invoke("set_avisos", { notifications: novo.notifications, celular: novo.celular, resumo });
  } catch (err) {
    resultado(String(err), "erro");
    return;
  }
  settings = { ...settings, ...novo };
  renderNotifyBtn();
  fecharPainel();
});

$<HTMLButtonElement>("avisos-cancel").addEventListener("click", fecharPainel);

async function loadSettings() {
  settings = (await call<Settings>("get_settings")) ?? settings;
  renderNotifyBtn();
  layoutSel.value = settings.layout;
  renderLayoutIcon();
}

/** O ícone do botão de arrumação acompanha a opção escolhida. */
const LAYOUT_ICON: Record<string, IconName> = {
  auto: "layout-grid",
  linha: "columns-4",
  "colunas-1": "rows-3",
  "colunas-2": "columns-2",
  "colunas-3": "columns-3",
  "colunas-4": "columns-4",
  destaque: "panel-left",
};
function renderLayoutIcon() {
  layoutWrap.firstElementChild!.replaceWith(icon(LAYOUT_ICON[layoutSel.value] ?? "layout-grid", 14));
}

layoutSel.addEventListener("change", async () => {
  const layout = layoutSel.value;
  if ((await call("set_layout", { layout })) !== undefined) settings.layout = layout;
  else layoutSel.value = settings.layout;
  renderLayoutIcon();
});

async function refresh() {
  accounts = (await call<Account[]>("list_accounts")) ?? [];
  if (editing) editing = accounts.find((a) => a.id === editing!.id) ?? null;
  render();
}

// ------------------------------------------------------------ + Conta

addBtn.addEventListener("click", () => {
  nameInput.value = "";
  urlInput.value = accounts.at(-1)?.url ?? "";
  abrirPainel("add");
  (urlInput.value ? nameInput : urlInput).focus();
});

$<HTMLButtonElement>("add-cancel").addEventListener("click", fecharPainel);

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const acc = await call<Account>("add_account", { name: nameInput.value, url: urlInput.value });
  if (!acc) return;
  painel = null;
  focused = null;
  await loadSettings();
  refresh();
});

// ------------------------------------------------------------ barra de baixo

gridBtn.addEventListener("click", () => setFocus(null));

$<HTMLButtonElement>("import-btn").addEventListener("click", () => call("importar_contas"));

muteAllBtn.addEventListener("click", async () => {
  const muted = !accounts.every((a) => a.muted);
  if ((await call("set_all_muted", { muted })) !== undefined) {
    for (const a of accounts) a.muted = muted;
    render();
  }
});

reloadAllBtn.addEventListener("click", () => call("reload_all_accounts"));

// Atalhos com o foco na interface (com o foco no jogo, quem cuida é o atalhos.js).
function shortcutFor(e: KeyboardEvent): string | null {
  if (e.isComposing) return null;
  const mod = e.ctrlKey || e.metaKey;
  // F5 e F11 sozinhos (Alt é ignorado: alguns teclados virtuais mandam junto).
  if (!mod && !e.shiftKey) {
    if (e.key === "F11") return "tela-cheia";
    if (e.key === "F5") return "recarregar";
    return null;
  }
  if (!mod || e.altKey) return null;
  if (e.code === "KeyR") return e.shiftKey ? "recarregar-todas" : "recarregar";
  if (e.shiftKey) return null;
  const digit = /^Digit([0-9])$/.exec(e.code);
  if (!digit) return null;
  return digit[1] === "0" ? "grade" : "conta-" + digit[1];
}

window.addEventListener(
  "keydown",
  (e) => {
    const action = shortcutFor(e);
    if (!action) return;
    e.preventDefault();
    if (!e.repeat) call("shortcut", { action });
  },
  true,
);

// ------------------------------------------------------------ atualização

type UpdateInfo = { version: string; notes: string | null };
let update: UpdateInfo | null = null;
let updateState: "idle" | "confirm" | "installing" = "idle";
let updatePercent: number | null = null;

function renderUpdate() {
  updateBtn.hidden = update === null;
  if (!update) return;
  updateBtn.disabled = updateState === "installing";
  updateBtn.classList.toggle("confirmar", updateState === "confirm");
  if (updateState === "installing") {
    updateBtn.replaceChildren(icon("download", 14), updatePercent === null ? "Baixando…" : `${updatePercent}%`);
    updateBtn.title = `Baixando a versão ${update.version}`;
  } else if (updateState === "confirm") {
    updateBtn.replaceChildren("Reiniciar e atualizar?");
    updateBtn.title = "Clique de novo: o app baixa a versão nova e reinicia (as contas recarregam)";
  } else {
    updateBtn.replaceChildren(icon("arrow-up", 14), update.version);
    updateBtn.title =
      `Atualizar para a versão ${update.version} (o app reinicia)` + (update.notes ? `\n\n${update.notes}` : "");
  }
}

updateBtn.addEventListener("click", async () => {
  if (updateState === "idle") {
    updateState = "confirm";
    renderUpdate();
    setTimeout(() => {
      if (updateState === "confirm") {
        updateState = "idle";
        renderUpdate();
      }
    }, 4000);
    return;
  }
  if (updateState !== "confirm") return;
  updateState = "installing";
  updatePercent = null;
  renderUpdate();
  // Se der certo o app reinicia e esta página some; se voltar, falhou.
  await call("install_update");
  updateState = "idle";
  renderUpdate();
});

listen<UpdateInfo | null>("update-available", ({ payload }) => {
  update = payload;
  renderUpdate();
});
listen<{ percent: number | null }>("update-progress", ({ payload }) => {
  updatePercent = payload.percent;
  renderUpdate();
});
call<UpdateInfo | null>("get_update").then((info) => {
  update = info ?? null;
  renderUpdate();
});

// Foco mudado por atalho apertado dentro de uma conta.
listen<string | null>("focus-changed", ({ payload }) => {
  focused = payload;
  render();
});

// ------------------------------------------------------------ salvar a edição

editForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  if (!editing) return;
  const updated = await call<Account>("update_account", {
    id: editing.id,
    edit: {
      name: editName.value,
      reloadHours: Number(editReload.value),
      retake: editRetake.value === "at" ? editRetakeAt.value : editRetake.value,
      reloadMemMb: Number(editMem.value),
      pauseAt: editPause.value === "on" ? `${editPauseDe.value}-${editPauseAte.value}` : "",
      economia: Number(editEconomia.value),
    },
  });
  if (!updated) return;
  editing = null;
  painel = null;
  await refresh();
});

$<HTMLButtonElement>("edit-cancel").addEventListener("click", fecharPainel);

// Sair da conta: o segundo clique (em até 4 s) confirma.
const sairBtn = $<HTMLButtonElement>("edit-sair");
let sairTimer: number | undefined;
function resetSair() {
  clearTimeout(sairTimer);
  sairBtn.textContent = "Sair da conta…";
  sairBtn.classList.remove("danger");
  sairBtn.parentElement!.classList.remove("confirmando");
}
sairBtn.addEventListener("click", async () => {
  if (!editing) return;
  if (!sairBtn.classList.contains("danger")) {
    sairBtn.textContent = "Apagar o login e os dados salvos desta conta?";
    sairBtn.classList.add("danger");
    sairBtn.parentElement!.classList.add("confirmando");
    sairTimer = window.setTimeout(resetSair, 4000);
    return;
  }
  resetSair();
  const id = editing.id;
  if ((await call("sair_da_conta", { id })) === undefined) return;
  fecharPainel();
});

// ------------------------------------------------------------ eventos do Rust

// A pausa programada pausou ou acordou uma conta.
listen("accounts-changed", () => refresh());

listen<StatusEvent>("account-status", ({ payload }) => {
  statuses.set(payload.id, payload);
  refreshQuedas();
  render();
});

listen<Usage[]>("account-usage", ({ payload }) => {
  usage.clear();
  for (const u of payload) usage.set(u.id, u);
  // O limite de memória só aparece onde a medição funciona de verdade.
  const memField = $<HTMLDivElement>("edit-mem-field");
  if (payload.length > 0 && memField.hidden) memField.hidden = false;
  renderUsage();
});

// Status emitidos antes de a interface carregar (os que chegaram depois já valem).
call<StatusEvent[]>("list_statuses").then((list) => {
  for (const st of list ?? []) if (!statuses.has(st.id)) statuses.set(st.id, st);
  render();
});

renderNotifyBtn();
loadSettings();
refresh();
refreshQuedas();

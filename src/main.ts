import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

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

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const chipsEl = $<HTMLDivElement>("chips");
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
const editTitle = $<HTMLSpanElement>("edit-title");
const editQuedas = $<HTMLOListElement>("edit-quedas");
const editDispTexto = $<HTMLSpanElement>("edit-disp-texto");
const editDispFaixa = $<HTMLDivElement>("edit-disp-faixa");
const barEl = document.querySelector<HTMLElement>(".bar")!;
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
const errorEl = $<HTMLParagraphElement>("error");
const emptyEl = $<HTMLElement>("empty");

let accounts: Account[] = [];
const statuses = new Map<string, StatusEvent>();
const usage = new Map<string, Usage>();
let focused: string | null = null;
let confirmingRemove: string | null = null;
let errorTimer: number | undefined;
let settings: Settings = { notifications: true, layout: "auto", celular: "", resumo_hora: "" };
/** Conta sendo editada no formulário da barra. */
let editing: Account | null = null;
/** Painel de avisos (🔔) aberto. */
let avisosOpen = false;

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

function button(label: string, title: string, onClick: () => void, cls = "") {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = label;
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
  notifyBtn.textContent = (settings.notifications ? "🔔" : "🔕") + (celular ? "📱" : "");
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
  syncBarHeight();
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
        li.append(quando, motivo, dur);
        return li;
      }),
    );
  }
  syncBarHeight();
}

function openEditor(acc: Account) {
  resetSair();
  form.hidden = true;
  avisosOpen = false;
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
  render();
  editName.focus();
  editName.select();
}

/** Com o painel de edição aberto, a barra cresce até caber o painel. */
let barHeight: number | null = null;
function syncBarHeight() {
  const panel = editing ? editForm : avisosOpen ? avisosForm : null;
  const h = panel ? barEl.offsetHeight + panel.offsetHeight : null;
  if (h === barHeight) return;
  barHeight = h;
  call("set_toolbar_height", { height: h });
}

// A grade do painel muda de linhas com a largura da janela.
window.addEventListener("resize", syncBarHeight);

function closeEditor() {
  editing = null;
  render();
}

// ------------------------------------------------------------ arrastar contas

/** Chip sendo arrastado para mudar a ordem das contas. */
let drag: { id: string; startX: number; chip: HTMLElement; moved: boolean; pointerId: number } | null = null;
/** O clique que vem logo depois de soltar não deve expandir a conta. */
let suppressClick = false;

function startDrag(e: PointerEvent, chip: HTMLElement, id: string) {
  if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
  drag = { id, startX: e.clientX, chip, moved: false, pointerId: e.pointerId };
  e.preventDefault(); // não começa seleção de texto (o clique continua funcionando)
}

chipsEl.addEventListener("pointermove", (e) => {
  if (!drag || e.pointerId !== drag.pointerId) return;
  if (!(e.buttons & 1)) {
    drag = null; // o botão foi solto sem a gente ver
    return;
  }
  if (!drag.moved) {
    if (Math.abs(e.clientX - drag.startX) < 6) return; // ainda é um clique
    drag.moved = true;
    drag.chip.classList.add("dragging");
    // Só captura agora: capturar no pointerdown mandaria o clique para o chip
    // em vez do nome, e clicar no nome deixaria de expandir a conta.
    drag.chip.setPointerCapture(e.pointerId);
  }
  const dragged = drag.chip;
  const others = [...chipsEl.querySelectorAll<HTMLElement>(".chip")].filter((c) => c !== dragged);
  const before = others.find((c) => {
    const r = c.getBoundingClientRect();
    return e.clientX < r.left + r.width / 2;
  });
  if ((before ?? null) !== dragged.nextElementSibling) chipsEl.insertBefore(dragged, before ?? null);
});

function endDrag(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointerId) return;
  const d = drag;
  drag = null;
  if (!d.moved) return;
  d.chip.classList.remove("dragging");
  window.getSelection()?.removeAllRanges();
  suppressClick = true;
  setTimeout(() => (suppressClick = false), 0);
  const ids = [...chipsEl.querySelectorAll<HTMLElement>(".chip")].map((c) => c.dataset.id!);
  if (ids.join() !== accounts.map((a) => a.id).join()) {
    const byId = new Map(accounts.map((a) => [a.id, a]));
    accounts = ids.map((id) => byId.get(id)!);
    call("reorder_accounts", { ids }).then((r) => {
      if (r === undefined) refresh(); // falhou: volta para a ordem salva
    });
  }
  render(); // inclui o que chegou durante o arraste (ex.: status de conta)
}
// Roda do mouse rola a faixa de chips de lado (quando não cabem todos).
chipsEl.addEventListener(
  "wheel",
  (e) => {
    if (Math.abs(e.deltaY) <= Math.abs(e.deltaX) || chipsEl.scrollWidth <= chipsEl.clientWidth) return;
    chipsEl.scrollLeft += e.deltaY;
    e.preventDefault();
  },
  { passive: false },
);

// Na janela: o botão pode ser solto fora da barra de chips.
window.addEventListener("pointerup", endDrag);
window.addEventListener("pointercancel", endDrag);

function render() {
  // Durante o arraste o DOM dos chips não pode ser refeito; endDrag renderiza.
  if (drag?.moved) return;
  editForm.hidden = editing === null;
  avisosForm.hidden = !avisosOpen;
  editTitle.hidden = editing === null && !avisosOpen;
  if (editing) editTitle.textContent = `Editar “${editing.name}”`;
  else if (avisosOpen) editTitle.textContent = "Avisos";
  syncBarHeight();
  const busy = !form.hidden || editing !== null || avisosOpen;
  notifyBtn.hidden = busy;
  chipsEl.hidden = busy;
  addBtn.hidden = busy;
  gridBtn.hidden = busy || focused === null;
  layoutSel.hidden = busy || focused !== null || accounts.length < 2;
  muteAllBtn.hidden = reloadAllBtn.hidden = busy || accounts.length < 2;
  const allMuted = accounts.every((a) => a.muted);
  muteAllBtn.textContent = allMuted ? "🔊" : "🔇";
  muteAllBtn.title = allMuted ? "Ativar o som de todas" : "Silenciar todas";
  emptyEl.hidden = accounts.length > 0;

  chipsEl.replaceChildren(
    ...accounts.map((acc, i) => {
      const st = statuses.get(acc.id);
      const chip = document.createElement("div");
      chip.className = "chip" + (focused === acc.id ? " focused" : "") + (acc.paused ? " paused" : "");
      chip.dataset.id = acc.id;
      chip.title = "Arraste para mudar a ordem";
      chip.addEventListener("pointerdown", (e) => startDrag(e, chip, acc.id));

      const dot = document.createElement("span");
      if (acc.paused) {
        dot.className = "dot paused";
        dot.title = STATUS_LABEL.paused;
      } else {
        dot.className = "dot " + (st?.status ?? "");
        dot.title = st ? STATUS_LABEL[st.status] + (st.detail ? `: ${st.detail}` : "") : "Iniciando";
      }

      const name = document.createElement("span");
      name.className = "name";
      name.textContent = acc.name;
      const hours = acc.reload_hours ?? 0;
      name.title = acc.paused
        ? `${acc.url}\nPausada: clique em ▶ para acordar`
        : `${acc.url}\nClique para expandir` +
          (i < 9 ? ` (Ctrl+${i + 1})` : "") +
          (hours ? `\nRecarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}` : "") +
          (acc.retake ? `\nSe for aberta em outro lugar, volta ${retakeLabel(acc.retake)}` : "") +
          (acc.reload_mem_mb ? `\nRecarrega se passar de ${formatMem(acc.reload_mem_mb * 1024 * 1024)}` : "") +
          (acc.economia ? `\nFora de vista: ${acc.economia} ${acc.economia === 1 ? "quadro" : "quadros"}/s` : "") +
          (acc.pause_at ? `\nDorme das ${acc.pause_at.replace("-", " às ")}` : "") +
          (noAr24.has(acc.id) ? `\nNo ar ${formatNoAr(noAr24.get(acc.id)!)} nas últimas 24 h` : "") +
          (quedas24.get(acc.id) ? `\n${quedas24.get(acc.id)} ${quedas24.get(acc.id) === 1 ? "queda" : "quedas"} nas últimas 24 h (veja no ⚙)` : "");
      name.addEventListener("click", () => {
        if (!suppressClick && !acc.paused) setFocus(focused === acc.id ? null : acc.id);
      });

      const muteBtn = button(acc.muted ? "🔇" : "🔊", acc.muted ? "Ativar som" : "Silenciar", async () => {
        const muted = !acc.muted;
        // Comandos sem retorno resolvem com null; undefined indica erro.
        if ((await call("set_muted", { id: acc.id, muted })) !== undefined) {
          acc.muted = muted;
          render();
        }
      });

      const reloadBtn = button("↻", "Recarregar (F5 com o foco na conta)", () => call("reload_account", { id: acc.id }));

      const zoom = acc.zoom ?? 1;
      const zoomEl = document.createElement("span");
      zoomEl.className = "zoom";
      const level = button(`${Math.round(zoom * 100)}%`, "Zoom da página (clique para voltar a 100%)", () =>
        setZoom(acc, 1),
      );
      level.classList.add("level");
      zoomEl.append(
        button("−", "Diminuir zoom", () => setZoom(acc, stepZoom(zoom, -1))),
        level,
        button("+", "Aumentar zoom", () => setZoom(acc, stepZoom(zoom, 1))),
      );

      const removing = confirmingRemove === acc.id;
      const removeBtn = button(
        removing ? "Remover?" : "✕",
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
          await loadSettings();
  refresh();
        },
        removing ? "danger" : "",
      );

      const settingsBtn = button("⚙", "Editar conta (nome, recargas, pausa programada…)", () => openEditor(acc));
      const pauseBtn = button(
        acc.paused ? "▶" : "⏸",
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
      );

      chip.append(dot, name);
      if (!acc.paused) {
        const use = document.createElement("span");
        use.className = "usage";
        chip.append(use);
      }
      if (hours && !acc.paused) {
        const timer = document.createElement("span");
        timer.className = "timer";
        timer.textContent = `⏱${hours}h`;
        timer.title = `Recarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}`;
        chip.append(timer);
      }
      if (acc.paused) chip.append(pauseBtn, settingsBtn, removeBtn);
      else chip.append(zoomEl, muteBtn, reloadBtn, pauseBtn, settingsBtn, removeBtn);
      return chip;
    }),
  );
  renderUsage();
}

function formatMem(bytes: number) {
  const mb = bytes / 1024 / 1024;
  if (mb < 1000) return `${Math.round(mb)} MB`;
  return `${(mb / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} GB`;
}

const formatCpu = (cpu: number) => `${cpu < 10 ? cpu.toLocaleString("pt-BR", { maximumFractionDigits: 1 }) : Math.round(cpu)}%`;

/** Atualiza só o texto do uso, sem refazer os chips (não fecha dicas abertas). */
function renderUsage() {
  const all = [...usage.values()].filter((u) => accounts.some((a) => a.id === u.id && !a.paused));
  const total =
    all.length > 1
      ? `\nTodas as contas: ${formatMem(all.reduce((s, u) => s + u.mem, 0))}` +
        (all.every((u) => u.cpu !== null) ? `, ${formatCpu(all.reduce((s, u) => s + u.cpu!, 0))} de CPU` : "")
      : "";
  for (const el of chipsEl.querySelectorAll<HTMLElement>(".usage")) {
    const u = usage.get(el.closest<HTMLElement>(".chip")!.dataset.id!);
    el.hidden = !u;
    if (!u) continue;
    el.textContent = formatMem(u.mem) + (u.cpu === null ? "" : ` · ${formatCpu(u.cpu)}`);
    el.classList.toggle("busy", (u.cpu ?? 0) >= 50);
    el.title =
      `Memória: ${formatMem(u.mem)}` +
      (u.cpu === null ? "" : `\nCPU: ${formatCpu(u.cpu)} de um núcleo`) +
      total +
      "\n(atualiza a cada 5 segundos)";
  }
}

// ------------------------------------------------------------ avisos (🔔)

function resultado(msg: string, cls: "" | "ok" | "erro") {
  avisosResultado.textContent = msg;
  avisosResultado.className = "resultado " + cls;
  avisosResultado.hidden = msg === "";
  syncBarHeight();
}

function closeAvisos() {
  avisosOpen = false;
  render();
}

notifyBtn.addEventListener("click", () => {
  form.hidden = true;
  editing = null;
  avisosOpen = true;
  avisosPc.checked = settings.notifications;
  avisosCelular.value = settings.celular;
  avisosResumo.value = settings.resumo_hora ? "on" : "";
  avisosResumoHora.value = settings.resumo_hora || "08:00";
  avisosResumoHora.hidden = !settings.resumo_hora;
  resultado("", "");
  render();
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
  closeAvisos();
});

$<HTMLButtonElement>("avisos-cancel").addEventListener("click", closeAvisos);
avisosForm.addEventListener("keydown", (e) => {
  if (e.key === "Escape") closeAvisos();
});
// A ajuda abre e fecha: a barra acompanha.
avisosForm.querySelector("details")!.addEventListener("toggle", syncBarHeight);

async function loadSettings() {
  settings = (await call<Settings>("get_settings")) ?? settings;
  renderNotifyBtn();
  layoutSel.value = settings.layout;
}

layoutSel.addEventListener("change", async () => {
  const layout = layoutSel.value;
  if ((await call("set_layout", { layout })) !== undefined) settings.layout = layout;
  else layoutSel.value = settings.layout;
});

async function refresh() {
  accounts = (await call<Account[]>("list_accounts")) ?? [];
  render();
}

addBtn.addEventListener("click", () => {
  editing = null;
  avisosOpen = false;
  form.hidden = false;
  nameInput.value = "";
  urlInput.value = accounts.at(-1)?.url ?? "";
  render();
  (urlInput.value ? nameInput : urlInput).focus();
});

$<HTMLButtonElement>("add-cancel").addEventListener("click", () => {
  form.hidden = true;
  render();
});

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const acc = await call<Account>("add_account", { name: nameInput.value, url: urlInput.value });
  if (!acc) return;
  form.hidden = true;
  focused = null;
  await loadSettings();
  refresh();
});

form.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    form.hidden = true;
    render();
  }
});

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

// Atalhos com o foco na barra (com o foco no jogo, quem cuida é o atalhos.js).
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
  if (updateState === "installing") {
    updateBtn.textContent = updatePercent === null ? "⬇ Baixando…" : `⬇ ${updatePercent}%`;
    updateBtn.title = `Baixando a versão ${update.version}`;
  } else if (updateState === "confirm") {
    updateBtn.textContent = "Reiniciar e atualizar?";
    updateBtn.title = "Clique de novo: o app baixa a versão nova e reinicia (as contas recarregam)";
  } else {
    updateBtn.textContent = `⬆ ${update.version}`;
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
  await refresh();
});

$<HTMLButtonElement>("edit-cancel").addEventListener("click", closeEditor);

// Sair da conta: o segundo clique (em até 4 s) confirma.
const sairBtn = $<HTMLButtonElement>("edit-sair");
let sairTimer: number | undefined;
function resetSair() {
  clearTimeout(sairTimer);
  sairBtn.textContent = "Sair da conta…";
  sairBtn.classList.remove("danger");
}
sairBtn.addEventListener("click", async () => {
  if (!editing) return;
  if (!sairBtn.classList.contains("danger")) {
    sairBtn.textContent = "Apagar o login e os dados salvos desta conta?";
    sairBtn.classList.add("danger");
    sairTimer = window.setTimeout(resetSair, 4000);
    return;
  }
  resetSair();
  const id = editing.id;
  if ((await call("sair_da_conta", { id })) === undefined) return;
  closeEditor();
});

editForm.addEventListener("keydown", (e) => {
  if (e.key === "Escape") closeEditor();
});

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
  if (payload.length > 0 && memField.hidden) {
    memField.hidden = false;
    syncBarHeight();
  }
  renderUsage();
});

// Status emitidos antes de a barra carregar (os que chegaram depois já valem).
call<StatusEvent[]>("list_statuses").then((list) => {
  for (const st of list ?? []) if (!statuses.has(st.id)) statuses.set(st.id, st);
  render();
});

loadSettings();
refresh();
refreshQuedas();

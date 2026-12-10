import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Account = {
  id: string;
  name: string;
  url: string;
  muted: boolean;
  zoom: number;
  reload_hours: number;
};
type Settings = { notifications: boolean };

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
  | "login";
type StatusEvent = { id: string; status: Status; detail: string | null };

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
const notifyBtn = $<HTMLButtonElement>("notify-btn");
const muteAllBtn = $<HTMLButtonElement>("mute-all-btn");
const reloadAllBtn = $<HTMLButtonElement>("reload-all-btn");
const updateBtn = $<HTMLButtonElement>("update-btn");
const errorEl = $<HTMLParagraphElement>("error");
const emptyEl = $<HTMLElement>("empty");

let accounts: Account[] = [];
const statuses = new Map<string, StatusEvent>();
let focused: string | null = null;
let confirmingRemove: string | null = null;
let errorTimer: number | undefined;
let settings: Settings = { notifications: true };
/** Conta sendo editada no formulário da barra. */
let editing: Account | null = null;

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
  notifyBtn.textContent = settings.notifications ? "🔔" : "🔕";
  notifyBtn.classList.toggle("off", !settings.notifications);
  notifyBtn.title = settings.notifications
    ? "Notificações ligadas: avisa quando uma conta fica fora do ar. Clique para desligar."
    : "Notificações desligadas. Clique para ligar.";
}

async function setFocus(id: string | null) {
  focused = id;
  await call("set_focus_account", { id });
  render();
}

function openEditor(acc: Account) {
  form.hidden = true;
  editing = acc;
  editName.value = acc.name;
  editReload.value = String(acc.reload_hours ?? 0);
  render();
  editName.focus();
  editName.select();
}

function closeEditor() {
  editing = null;
  render();
}

function render() {
  editForm.hidden = editing === null;
  const busy = !form.hidden || editing !== null;
  chipsEl.hidden = busy;
  addBtn.hidden = busy;
  gridBtn.hidden = busy || focused === null;
  muteAllBtn.hidden = reloadAllBtn.hidden = busy || accounts.length < 2;
  const allMuted = accounts.every((a) => a.muted);
  muteAllBtn.textContent = allMuted ? "🔊" : "🔇";
  muteAllBtn.title = allMuted ? "Ativar o som de todas" : "Silenciar todas";
  emptyEl.hidden = accounts.length > 0;

  chipsEl.replaceChildren(
    ...accounts.map((acc, i) => {
      const st = statuses.get(acc.id);
      const chip = document.createElement("div");
      chip.className = "chip" + (focused === acc.id ? " focused" : "");

      const dot = document.createElement("span");
      dot.className = "dot " + (st?.status ?? "");
      dot.title = st ? STATUS_LABEL[st.status] + (st.detail ? `: ${st.detail}` : "") : "Iniciando";

      const name = document.createElement("span");
      name.className = "name";
      name.textContent = acc.name;
      const hours = acc.reload_hours ?? 0;
      name.title =
        `${acc.url}\nClique para expandir` +
        (i < 9 ? ` (Ctrl+${i + 1})` : "") +
        (hours ? `\nRecarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}` : "");
      name.addEventListener("click", () => setFocus(focused === acc.id ? null : acc.id));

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

      const settingsBtn = button("⚙", "Editar conta (nome e recarga programada)", () => openEditor(acc));

      chip.append(dot, name);
      if (hours) {
        const timer = document.createElement("span");
        timer.className = "timer";
        timer.textContent = `⏱${hours}h`;
        timer.title = `Recarrega a cada ${hours} ${hours === 1 ? "hora" : "horas"}`;
        chip.append(timer);
      }
      chip.append(zoomEl, muteBtn, reloadBtn, settingsBtn, removeBtn);
      return chip;
    }),
  );
}

notifyBtn.addEventListener("click", async () => {
  const enabled = !settings.notifications;
  if ((await call("set_notifications", { enabled })) !== undefined) {
    settings.notifications = enabled;
    renderNotifyBtn();
  }
});

async function loadSettings() {
  settings = (await call<Settings>("get_settings")) ?? settings;
  renderNotifyBtn();
}

async function refresh() {
  accounts = (await call<Account[]>("list_accounts")) ?? [];
  render();
}

addBtn.addEventListener("click", () => {
  editing = null;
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
    name: editName.value,
    reloadHours: Number(editReload.value),
  });
  if (!updated) return;
  editing = null;
  await refresh();
});

$<HTMLButtonElement>("edit-cancel").addEventListener("click", closeEditor);

editForm.addEventListener("keydown", (e) => {
  if (e.key === "Escape") closeEditor();
});

listen<StatusEvent>("account-status", ({ payload }) => {
  statuses.set(payload.id, payload);
  render();
});

// Status emitidos antes de a barra carregar (os que chegaram depois já valem).
call<StatusEvent[]>("list_statuses").then((list) => {
  for (const st of list ?? []) if (!statuses.has(st.id)) statuses.set(st.id, st);
  render();
});

loadSettings();
refresh();

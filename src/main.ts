import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Account = { id: string; name: string; url: string; muted: boolean };
type Status = "loading" | "ok" | "retrying" | "crashed" | "frozen";
type StatusEvent = { id: string; status: Status; detail: string | null };

const STATUS_LABEL: Record<Status, string> = {
  loading: "Carregando",
  ok: "Rodando",
  retrying: "Sem conexão, tentando de novo",
  crashed: "Caiu, recarregando",
  frozen: "Travou, recarregando",
};

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const chipsEl = $<HTMLDivElement>("chips");
const form = $<HTMLFormElement>("add-form");
const nameInput = $<HTMLInputElement>("add-name");
const urlInput = $<HTMLInputElement>("add-url");
const addBtn = $<HTMLButtonElement>("add-btn");
const gridBtn = $<HTMLButtonElement>("grid-btn");
const errorEl = $<HTMLParagraphElement>("error");
const emptyEl = $<HTMLElement>("empty");

let accounts: Account[] = [];
const statuses = new Map<string, StatusEvent>();
let focused: string | null = null;
let confirmingRemove: string | null = null;
let errorTimer: number | undefined;

function showError(msg: string) {
  errorEl.textContent = msg;
  errorEl.hidden = false;
  clearTimeout(errorTimer);
  errorTimer = window.setTimeout(() => (errorEl.hidden = true), 5000);
}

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

async function setFocus(id: string | null) {
  focused = id;
  await call("set_focus_account", { id });
  render();
}

function render() {
  const adding = !form.hidden;
  chipsEl.hidden = adding;
  addBtn.hidden = adding;
  gridBtn.hidden = adding || focused === null;
  emptyEl.hidden = accounts.length > 0;

  chipsEl.replaceChildren(
    ...accounts.map((acc) => {
      const st = statuses.get(acc.id);
      const chip = document.createElement("div");
      chip.className = "chip" + (focused === acc.id ? " focused" : "");

      const dot = document.createElement("span");
      dot.className = "dot " + (st?.status ?? "");
      dot.title = st ? STATUS_LABEL[st.status] + (st.detail ? `: ${st.detail}` : "") : "Iniciando";

      const name = document.createElement("span");
      name.className = "name";
      name.textContent = acc.name;
      name.title = `${acc.url}\nClique para expandir`;
      name.addEventListener("click", () => setFocus(focused === acc.id ? null : acc.id));

      const muteBtn = button(acc.muted ? "🔇" : "🔊", acc.muted ? "Ativar som" : "Silenciar", async () => {
        const muted = !acc.muted;
        // Comandos sem retorno resolvem com null; undefined indica erro.
        if ((await call("set_muted", { id: acc.id, muted })) !== undefined) {
          acc.muted = muted;
          render();
        }
      });

      const reloadBtn = button("↻", "Recarregar", () => call("reload_account", { id: acc.id }));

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
          await refresh();
        },
        removing ? "danger" : "",
      );

      chip.append(dot, name, muteBtn, reloadBtn, removeBtn);
      return chip;
    }),
  );
}

async function refresh() {
  accounts = (await call<Account[]>("list_accounts")) ?? [];
  render();
}

addBtn.addEventListener("click", () => {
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
  await refresh();
});

form.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    form.hidden = true;
    render();
  }
});

gridBtn.addEventListener("click", () => setFocus(null));

listen<StatusEvent>("account-status", ({ payload }) => {
  statuses.set(payload.id, payload);
  render();
});

refresh();

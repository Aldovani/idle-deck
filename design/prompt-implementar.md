# Tarefa: aplicar o novo visual do Idle Deck

## Contexto
O Idle Deck é um app Tauri 2 (Rust + TypeScript sem framework). A interface de hoje é uma barra horizontal no topo: a webview `toolbar`, feita de `index.html`, `src/main.ts` e `src/style.css`. Cada conta é uma webview nativa filha, posicionada pelo Rust (`relayout` em `src-tauri/src/lib.rs` e `src-tauri/src/layout.rs`).

O novo visual já está desenhado e muda só a interface. **Não entra nenhuma função nova.** As únicas novidades são mostrar na tela algumas informações que hoje só aparecem em dicas (listadas abaixo).

## Referências (leia antes de começar)
- `design/png/01 … 10`: a fonte da verdade. Siga estes PNGs.
- `design/idle-deck-telas.figcraft`, página "Telas do app": o arquivo editável, para tirar medidas (`figcraft-cli info` / `figcraft-cli export`).
- **Não implementar** nada de `design/png/propostas/` (página "Propostas").
- As telas 09 (bandeja e notificações) e 10 (celular) já são o que o app faz hoje. Servem só de referência, não mexer.

## Nova estrutura da janela
```
┌──────────────┬──────────────────────────────┬──────────────┐
│ barra lateral│ área das contas (webviews)   │ painel (só   │
│ 300px        │ padding 10, gap 10           │ quando abre) │
│              │                              │ 344px        │
├──────────────┴──────────────────────────────┴──────────────┤
│ barra de baixo · 40px                                      │
└────────────────────────────────────────────────────────────┘
```
- **Barra lateral:** marca (logo e "Idle Deck"), "CONTAS" com a quantidade, um cartão por conta (substitui os chips), o botão "+ Conta" e, no pé, o quadro de atalhos.
- **Área das contas:** o espaço que sobra. As webviews ficam aqui.
- **Painel à direita:** só abre para ⚙ Editar conta, 🔔 Avisos ou + Conta. Substitui o painel que hoje faz a barra crescer e o formulário de adicionar que fica dentro da barra.
- **Barra de baixo:** a arrumação (ou o botão "Grade · Ctrl 0" quando há conta expandida). À direita: "Todas: X · Y% de CPU", silenciar todas, recarregar todas, botão de atualização e 🔔 (com 📱 quando há link de celular).
- **Barra de título:** a do mock é a decoração nativa da janela. Não fazer uma barra de título própria.

## Mudança no Rust (obrigatória)
Hoje o `relayout` reserva só uma faixa no topo (`bar_h` e `set_toolbar_height`). Trocar por margens:
- **Novo comando:** `set_chrome { left, right, bottom }`, que guarda as margens no `AppState`. O front chama quando abre ou fecha um painel e quando a janela muda de tamanho. Remover o `set_toolbar_height` e o `syncBarHeight`.
- **Webview `toolbar`:** ocupa sempre a janela inteira (0, 0, L, A).
- **Contas:** ficam no retângulo `x = left + 10`, `y = 10`, `w = L − left − right − 20`, `h = A − bottom − 20`. O espaço entre elas é de 10 px, passado pelo parâmetro `gap` de `layout::cells`.
- **Conta expandida:** usa o mesmo retângulo. As contas escondidas continuam com 1 px, como hoje (não mudar).
- **Sem contas:** igual a hoje, com a toolbar na janela inteira.
- Os testes de `layout.rs` continuam passando. Se mudar `cells`, adicionar um teste.

## ⚠️ As contas ficam por cima do HTML
As contas são webviews nativas, desenhadas acima da `toolbar`. **Nada do HTML aparece por cima da área das contas.** Por isso:
- **Dicas:** continuar usando `title` (a dica do sistema), como hoje. As telas 01 e 04 mostram a dica do sistema, não um componente HTML.
- **Arrumação:** manter o `<select>` (o menu que ele abre é nativo) ou abrir o menu dentro da barra de baixo ou da lateral. Não fazer dropdown em HTML por cima das contas.
- **Painéis:** ficam na lateral justamente por isso.

## Cartão da conta (substitui o `.chip` em `render()`)
- **Linha 1:**
  - Número da conta (1 a 9, o atalho Ctrl+N). Com o mouse em cima vira a alça de arrastar, e o arraste continua o mesmo de hoje.
  - Bolinha de status, com as mesmas classes e cores.
  - Nome. O clique expande a conta, com o mesmo handler.
  - "⏱Nh" se houver recarga programada.
  - À direita, o uso "320 MB · 4%". CPU de 50% ou mais fica amarela (classe `busy`).
- **Linha 2:** o texto do status (`STATUS_LABEL`).
  - Vermelho para taken, blocked e login.
  - Amarelo para retrying, crashed, frozen e waiting.
  - Conta pausada com pausa programada: "Pausada · dorme das HH:MM às HH:MM".
- **Linha 3:** zoom − % + (o mesmo comportamento de hoje), som, ↻, ⏸, ⚙, ✕.
  - Conta pausada: só ▶ (em destaque azul), ⚙ e ✕.
- **Estados:**
  - Conta expandida ou em edição: fundo `--bg-selected` e borda `--border-selected`.
  - Conta em edição: o ⚙ fica azul.
  - Remover: no primeiro clique, o ✕ vira "Remover?" em vermelho, com a mesma lógica de 3 s.
- Manter todo o `title` atual do nome. É a dica que aparece na tela 01.

## Barra de baixo
- **Arrumação:** `#layout-sel`, escondido com menos de 2 contas ou com uma conta expandida. O `#grid-btn` vira "Grade" com as teclas Ctrl 0.
- **Total de todas as contas:** hoje existe só na dica do `renderUsage`. Mostrar como texto: "Todas: 1,2 GB · 68% de CPU". A CPU fica amarela quando alguma conta está com 50% ou mais. Esconder com menos de 2 contas abertas ou sem dados.
- **Botões:** `#mute-all-btn` e `#reload-all-btn`, ambos escondidos com menos de 2 contas, como hoje.
- **`#update-btn`, com 3 estados:**
  - "⬆ 0.2.0": fundo azul suave.
  - "Reiniciar e atualizar?": azul sólido.
  - "⬇ 42%": desabilitado.
- **`#notify-btn`:** 🔔 ou 🔕, com 📱 quando há link de celular.

## Painéis à direita
Os formulários e ids continuam os mesmos (`edit-form`, `avisos-form`, `add-form`). Só mudam de lugar e de estilo. Cada painel tem cabeçalho com título e ✕ (Esc fecha), conteúdo com rolagem e rodapé fixo com os botões. Só um painel fica aberto por vez, como hoje.
- **Editar:**
  - Os campos vêm na ordem do mock.
  - Ao lado de cada rótulo, um ⓘ com o `title` que hoje está no `.campo`.
  - "No ar" com a faixa das 24 h, e "Últimas quedas" com uma linha por queda.
  - Rodapé: Salvar, Cancelar e "Sair da conta…". A confirmação de 4 s que já existe vira um botão vermelho de largura total.
- **Avisos:**
  - **Notificação do sistema:** a caixa de marcar, seguida da lista dos 4 gatilhos (fora do ar há mais de 2 min, voltou, caiu 3 vezes em 10 min, precisa de você) e de "Clicar no aviso abre a janela com a conta expandida.".
  - **Celular:** campo do link, botão Testar e o resultado. Depois, "Aceita link do ntfy, Discord, Telegram, Slack" e "Os mesmos avisos chegam no celular, mesmo com as notificações deste computador desligadas.".
  - **Resumo diário:** o select, a hora e "Mandar um agora".
  - **Ajuda:** `<details>` "Como pegar o link", fechado por padrão, e o aviso em amarelo.
  - **Rodapé:** Salvar e Cancelar.
- **+ Conta:**
  - Campos Nome e URL do jogo.
  - Caixa azul: "Para usar várias contas do mesmo jogo, adicione a mesma URL mais de uma vez. Cada conta tem sua própria sessão."
  - Rodapé: Adicionar e Cancelar.

## Atalhos (pé da barra lateral)
| Teclas | Texto |
|---|---|
| Ctrl 1…9 | expande a conta |
| Ctrl 0 | volta para a grade |
| F5 | recarrega a conta (ou Ctrl+R) |
| Ctrl ⇧ R | recarrega todas |
| F11 | tela cheia |

Depois da lista: "Arraste um cartão para mudar a ordem.". No macOS, mostrar ⌘ no lugar de Ctrl.

## Sem contas (tela 08)
O texto atual, o logo com 64 px, a lista com ícones e o link "importe a lista" (`#import-btn`). A barra lateral fica só com a marca, o "+ Conta" e os atalhos.

## Tokens
```css
:root {
  --bg-window:#0B0C0E; --bg-base:#101113; --bg-panel:#141517; --bg-raised:#1A1B1E;
  --bg-hover:#202226; --bg-selected:#1A2430;
  --border-subtle:#1F2124; --border-default:#2A2C30; --border-strong:#383B40; --border-selected:#35506E;
  --text-primary:#ECECEE; --text-secondary:#A3A6AC; --text-tertiary:#6E7279;
  --accent:#4C9DFF; --accent-soft:#1B2B40;
  --ok:#3FBF7F; --ok-soft:#16261E; --warn:#E3AE4A; --warn-soft:#2B2416;
  --bad:#E5575A; --bad-soft:#2A1719; --bad-border:#4A2326;
}
```
- **Fonte:** Inter, empacotada no app (ex.: `@fontsource-variable/inter`). Sem CDN, porque o app roda offline. Fallback `system-ui`. Números com `font-variant-numeric: tabular-nums`.
- **Raios:** cartões 10, botões e campos 7–8. O painel não tem raio.
- **Ícones:** SVG inline com traço de 1,5 (estilo Lucide; pode usar o pacote `lucide`).
- **Logo:** o mesmo de `src-tauri/icons/icon.png`, como SVG inline: quadrado #1E2129 com 4 blocos (#5B8CFF, #3ECF7A, #F0B429, #8B92A3).

## Regras do projeto
- **Git:** branch `feature/novo-visual` a partir da `develop`, com PR para a `develop`. **Nunca** fazer push ou merge na `main`.
- **Dados reais:** **nunca** usar nem apagar `~/.config/app.idledeck.desktop` ou `~/.local/share/app.idledeck.desktop`, porque são as contas reais. Testar só com `npm run tauri dev`, que usa o identificador `.dev`. Antes, conferir `pgrep -x idle-deck`.
- **Comportamento:** não mudar nada. Os comandos Tauri continuam os mesmos (exceto `set_chrome`), e as chaves em `settings.json` e `accounts.json` também.
- **Build:** `cargo test` e `npm run build` precisam passar.
- **Testar no Linux:**
  - redimensionar a janela;
  - abrir e fechar cada painel;
  - expandir uma conta (Ctrl+1 e Ctrl+0);
  - arrumação Destaque;
  - 0, 1 e 5 contas;
  - conta pausada;
  - remover uma conta;
  - os 3 estados da atualização.

## Entrega
Capturas das telas 01 a 08 rodando, ao lado dos PNGs do design, e a lista do que ficou diferente e o motivo.

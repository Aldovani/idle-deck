# Quati: guia rápido do logo

O símbolo é a cabeça do quati de perfil: focinho comprido, máscara branca no olho e o nariz separado por um vão.
É montado só com círculos e tangentes (`gerar_logo.py` gera todos os SVG principais; rode `python3 gerar_logo.py brand`
na raiz do projeto para refazer).

## Arquivos

| Arquivo | Uso |
|---|---|
| `quati-simbolo-cor.svg` | Símbolo em laranja, o principal |
| `quati-simbolo.svg` / `-black` / `-white` / `-mono-e9893b` | Uma cor: preto, branco (fundo escuro), laranja |
| `quati-simbolo-pequeno.svg` | Versão simplificada (sem sobrancelha, bochecha e pupila) para 16–32 px: bandeja, favicon, barra lateral |
| `quati-app-icon.svg` | Ícone do app: símbolo laranja num quadrado grafite arredondado (fonte de `src-tauri/icons`) |
| `quati-nome.svg` | Só o nome, "quati" em minúsculas, traço único |
| `quati-horizontal-cor.svg` | Símbolo + nome lado a lado, para fundo claro |
| `quati-horizontal-escuro.svg` | O mesmo para fundo escuro (nome em creme) |
| `quati-empilhado-cor.svg` | Símbolo em cima, nome embaixo |
| `png/` | PNGs (horizontal em 1200 px, ícone do app em 1024 px) |
| `web/` | favicon.ico, favicon.svg, ícones 192/512, apple-touch-icon, manifest e o trecho para o `<head>` |
| `apresentacao/` | Prancha com o símbolo aplicado (`apresentacao.html` e `slides/*.png`) |

## Cores

| Nome | HEX | RGB | Uso |
|---|---|---|---|
| Laranja quati | `#E9893B` | 233 137 59 | Símbolo |
| Grafite | `#17181C` | 23 24 28 | Fundo do ícone do app |
| Tinta | `#141519` | 20 21 25 | Nome sobre fundo claro |
| Creme | `#F3ECE2` | 243 236 226 | Nome sobre fundo escuro |

O laranja sobre o grafite tem bom contraste. Sobre branco, o laranja serve para o símbolo, mas não para texto pequeno.

## Regras

- **Espaço livre:** em volta do logo, deixe pelo menos a altura do nariz (o círculo da ponta do focinho) multiplicada por dois.
- **Tamanho mínimo:** símbolo completo a partir de 48 px. Abaixo disso, use `quati-simbolo-pequeno.svg`.
  Horizontal a partir de 96 px de largura.
- **Fundos:** laranja sobre grafite, claro ou creme. Em foto ou fundo colorido, use a versão branca ou preta.
- **Não fazer:** esticar ou girar o símbolo; virar o quati para a esquerda; trocar as cores; pôr sombra,
  contorno ou degradê; escrever o nome com outra fonte.

## Observações

- O nome é desenhado com traços (círculos e linhas), não com uma fonte, então não há licença de fonte envolvida.
- Não foi feita busca de marca registrada. Antes de divulgar, vale pesquisar "Quati" no INPI e em lojas de apps.

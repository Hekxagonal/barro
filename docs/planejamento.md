# Planejamento: motor de modelagem orgânica em Rust para o Claude Code

Dec 14, 2026 · @Flavio

## Visão geral

O objetivo é um motor headless em Rust, operado pelo Claude Code via MCP, que modela formas orgânicas a partir de estrutura e intenção, e não de vértices. O Claude descreve um esqueleto, raios e junções suaves; o motor calcula a superfície, como o Illustrator faz com pontos de controle de uma curva.

O Sculta resolve bem o lado geométrico: B-rep, booleanas CSG duras, peças com medidas exatas. Formas orgânicas pedem o oposto: junções contínuas, volumes que se fundem e detalhe de escultura. Por isso o núcleo aqui é um campo de distância com sinal (SDF) com booleanas suaves, e a malha só aparece no final.

**Foco da v1:** peças orgânicas para impressão 3D, como figuras, miniaturas e formas decorativas. Esse uso fica completo só com este motor. Modelos para jogos (topologia de quads, orçamento de polígonos) ficam como melhoria futura.

**Saídas esperadas:** malhas STL e 3MF watertight e em escala real, GLB e OBJ para troca, renders de pré-visualização e um visualizador ao vivo opcional.

**Fora do escopo deste projeto:** rig, pesos de skin, UV, texturas, materiais PBR, animação e simulação física. Ficam para um projeto irmão (ver Projeto irmão).

## Princípios de design

Todas as decisões partem de uma premissa: o Claude é bom em estrutura e hierarquia, e fraco em coordenadas soltas.

1. **Estrutura antes de geometria.** O Claude descreve partes (tronco, pescoço, cabeça) e como se ligam. Ele nunca posiciona vértices.
2. **Referências relativas.** Partes se ancoram em outras (`torso.top`, `head.local(0.1, 0.2, 0.4)`), em unidades proporcionais ao corpo. O modelo é sempre relativo: a escala real só existe quando se informa a altura alvo, como export(height: 80mm), e o inspect recebe a mesma altura para as checagens em milímetros. Mudar o tronco move tudo o que depende dele.
3. **Suavidade por padrão.** Toda união é suave. A junção dura é a exceção, pedida de forma explícita com `k: 0`.
4. **Poucos tokens.** A spec da linguagem cabe em cerca de 2 mil tokens e as ferramentas MCP em menos de mil, para sobrar contexto para o modelo.
5. **Transacional e determinístico.** Cada `eval` é tudo ou nada, com rollback. O mesmo script gera sempre a mesma malha.
6. **O Claude precisa ver.** Toda alteração pode devolver render multi-vista e métricas numéricas, para que o Claude corrija o próprio trabalho.
7. **Erros que ensinam.** Mensagens de erro dizem o que corrigir ("`neck` não toca `torso`: distância 0.12, aumente o raio ou use `attach`").

## Arquitetura

O projeto é um workspace Cargo com oito crates. O núcleo não sabe nada de MCP, então a CLI, o servidor e um futuro build WASM usam exatamente o mesmo código. O visualizador só escuta eventos do core.

Quem chama quem, de cima para baixo:

1. **Entradas.** O Claude Code usa o `barro-mcp` (5 ferramentas via rmcp) ou o `barro-cli` (run, view, export, watch). Os dois chamam o `barro-core`.
2. **`barro-core`.** Coordena tudo: cena, revisões, rollback, inspect e o canal de eventos.
3. **`barro-lang`.** Parser, AST e âncoras relativas. Transforma o script no grafo SDF.
4. **`barro-sdf`.** Primitivas, blends, bytecode e avaliação paralela do grafo.
5. **Saídas.** O `barro-render` (raymarch na CPU, PNG multi-vista) e o `barro-mesh` (Surface Nets, remesh, STL, 3MF, GLB e OBJ) leem o mesmo grafo.
6. **`barro-viewer`.** Fica de lado: só escuta os eventos do core por WebSocket e mostra a cena numa página local, só de leitura, para você no navegador.

O parser transforma a DSL em um grafo SDF; render e malha leem esse grafo sem conhecer a linguagem.

| Crate | Dependências externas principais |
| --- | --- |
| barro-lang | `chumsky`, `miette` (erros legíveis) |
| barro-sdf | `glam`, `rayon` |
| barro-mesh | `fast-surface-nets`, `gltf-json`, `stl_io` |
| barro-render | `image`, `rayon`, `ab_glyph` (rótulos) |
| barro-core | `serde`, `serde_json`, `tokio` (canal de eventos) |
| barro-mcp | `rmcp`, `tokio` |
| barro-cli | `clap`, `notify` (modo watch) |
| barro-viewer | `axum` (WebSocket), `rust-embed`, three.js embutido |

## Linguagem declarativa (DSL)

A linguagem descreve uma árvore de partes nomeadas e operações de mistura. Ela é avaliada em um grafo de SDF, não executada passo a passo, e por isso pode ser reavaliada de forma incremental quando uma parte muda.

Exemplo de uma criatura simples:

```
torso     = sweep(spline[(0,0,0),(0,1.2,0.1),(0,2,0)], radius[0.6,0.7,0.45])
neck      = sweep(from: torso.top, dir: up, len: 0.4, radius[0.25,0.2])
head      = ellipsoid(at: neck.end + up*0.35, size[0.4,0.5,0.45])
body      = blend(torso, neck, k:0.15) |> blend(head, k:0.1)
eye_l     = sphere(at: head.local(0.15,0.1,0.4), r:0.08)
body_eyes = carve(body, mirror_x(eye_l), k:0.03)
figure    = sculpt(body_eyes, inflate, at: torso.local(0,0.6,0.5), r:0.3, amt:0.05)
```

Regras da linguagem:

- **Nomes são partes.** Toda atribuição cria uma parte consultável, com âncoras automáticas (`top`, `bottom`, `end`, `axis(t)`, `local(u,v,w)`).
- **Unidades relativas.** `local(u,v,w)` usa o sistema de coordenadas da própria parte, normalizado de −1 a 1. Isso evita que o Claude calcule posições absolutas.
- **Pipe `|>`.** Encadeia operações sem criar nomes intermediários.
- **Simetria nativa.** `mirror_x`, `mirror_y`, `mirror_z` e `radial(n)` para patas, dedos e tentáculos.
- **Gramática formal.** Um arquivo `.gbnf` permite decodificação restrita em modelos locais e serve de spec curta para o Claude.
- **Eixos.** Como num desenho no papel: X para a direita, Y para cima e Z saindo da folha em direção a quem olha, que é a frente do modelo. `up` é +Y. A conversão acontece só no export: STL e 3MF saem girados para Z para cima, como os fatiadores esperam; GLB e OBJ ficam em Y para cima.

Parser: `chumsky`, com recuperação de erros (todos os erros de um `eval` voltam de uma vez) e spans precisos, para que cada mensagem aponte a linha e a parte exatas. Os diagnósticos são formatados com `miette`. O `.gbnf` é mantido à mão e verificado por teste.

### Semântica da cena

A cena é o conjunto de definições nomeadas que o motor guarda entre um `eval` e outro. Três regras definem como ela se comporta:

- **Nomes únicos, e redefinir é editar.** Cada nome tem uma só definição. Enviar de novo `eye_l = sphere(..., r: 0.10)` troca essa definição e recalcula tudo o que depende dela; o resto do script não precisa ser reenviado. Um nome não pode aparecer na própria definição (`body = carve(body, ...)` é erro, com a sugestão de um nome novo).
- **O modelo é a parte que nenhuma outra usa.** Uma parte usada dentro de outra vira ingrediente e não aparece sozinha no render nem no export. No exemplo, só `figure` é o modelo. Se sobrar mais de uma parte sem uso, o motor avisa, e o Claude indica a certa com `export(figure)`.
- **Corrigir.** `remove(nome)` apaga uma definição; se outra parte depender dela, o motor recusa e diz qual. A ferramenta `history` volta a cena a uma revisão anterior.

## Núcleo SDF

Toda forma é uma função que devolve a distância com sinal até a superfície: negativa dentro, positiva fora. A mistura de formas vira aritmética sobre essas distâncias, e é isso que garante junções suaves sem esforço.

### Primitivas orgânicas

| Primitiva | Uso típico | Parâmetros principais |
| --- | --- | --- |
| `sweep` | membros, dedos, caudas, tronco | spline Catmull-Rom, perfil de raio, seção elíptica opcional |
| `ellipsoid` | cabeça, músculos, almofadas | centro, eixos, rotação |
| `capsule` / `cone_capsule` | ossos simples, falanges | dois pontos, dois raios |
| `blob` | massas de gordura, bochechas | centro, raio, falloff |
| `skeleton` | corpo inteiro a partir de uma árvore de juntas; atalho para sweep + blend, fora da v1 até o eval de agente mostrar que faz falta | juntas, raio por junta |
| `sphere`, `torus` | olhos, narinas, orelhas | básicos |

O `sweep` é a primitiva central e a mais difícil de fazer bem. A distância exata a uma spline exige achar o ponto mais próximo por Newton com chute inicial em amostras. Para manter a SDF "honesta" com raio variável, o passo do raymarch precisa ser reduzido pela constante de Lipschitz.

### Operações de mistura

A união suave usa o smooth min polinomial:

```latex
h = \max(k - |a-b|, 0)/k, \quad \mathrm{smin}(a,b,k) = \min(a,b) - h^2 k / 4
```

- `blend(a, b, k)`: união suave; `k` é o raio do filete em unidades do modelo.
- `carve(a, b, k)`: subtração suave, para órbitas, narinas e umbigo.
- `intersect(a, b, k)`: interseção suave.
- `attach(child, parent, k)`: `blend` que também registra a hierarquia, usada pelo inspect e pela cor por parte no visualizador.
- `flat_base(a, y)`: corte reto por um plano horizontal, para a peça assentar na mesa de impressão. É a única operação dura por padrão (fase 1).
- `hollow(a, parede)`: deixa a peça oca, com a espessura de parede dada na escala real; furos de drenagem, para resina, ficam para depois (fase 2).

### Deformações

- **Domínio:** `twist`, `bend`, `taper`, `scale_along(spline)`, aplicadas antes de avaliar a primitiva.
- **Brushes de escultura:** `inflate`, `flatten`, `pinch`, `crease`, cada um com centro, raio e falloff suave.
- **Detalhe:** `noise(scale, amp)` com ruído de gradiente 3D, para pele e rugas leves.

### Avaliação rápida

- Árvore de SDF compilada em uma lista de instruções em pilha, sem alocação por ponto.
- Bounding boxes por nó para descartar subárvores longe do ponto avaliado.
- Avaliação em lote por octree com poda por intervalo: só se avaliam células perto da superfície.
- Paralelismo com `rayon` e SIMD em `glam::Vec3A`.

## Geração de malha e export

A malha final, em resolução total, é gerada só quando o Claude pede um export ou métricas que dependem dela. O view do Claude é renderizado direto da SDF por raymarching. O visualizador usa uma malha leve de pré-visualização, gerada a cada revisão.

1. **Extração:** Surface Nets em grade uniforme, dividida em blocos, desde a fase 0 (simples, robusto, sem casos ambíguos). Dual Contouring com QEF e a octree adaptativa entram na fase 3, para preservar vincos como lábios e unhas.
2. **Limpeza:** remoção de componentes soltos, garantia de malha manifold e watertight.
3. **Remesh isotrópico:** triângulos de tamanho uniforme, com densidade guiada pela curvatura (mais detalhe no rosto, menos nas costas).
4. **Decimação:** QEM até um orçamento de triângulos (`target_tris`), para manter os arquivos leves.
5. **Quad remesh guiado pelo esqueleto (melhoria futura, para modelos de jogos):** anéis de quads seguindo cada `sweep`, como o modificador Skin do Blender. É o que gera uma malha que deforma bem.

| Formato | Fase | Observação |
| --- | --- | --- |
| STL / 3MF | 1 | formato principal; watertight e em escala real (mm) |
| GLB / glTF | 1 | pré-visualização e troca; normais suaves |
| OBJ | 1 | troca simples com outros programas |
| `.sdf` (grade VDB-like) | 3 | para reabrir e continuar esculpindo |

Crates candidatas: `fast-surface-nets`, `gltf` / `gltf-json`, `meshopt` (bindings), um crate de 3MF a escolher, e implementação própria de remesh e QEM.

## Feedback para o Claude

A qualidade final depende mais deste ciclo do que de qualquer primitiva: o Claude só corrige o que consegue ver ou medir.

### Render multi-vista

- Uma única imagem PNG em grade 2×2: frente, lado, 3/4 e topo, por padrão com 512 px por vista.
- Raymarching na CPU direto da SDF, com sombreamento matcap neutro e oclusão ambiente simples. Sem GPU, roda em container.
- Modos extras: silhueta preta (avalia proporções), mapa de curvatura (mostra junções mal suavizadas) e destaque por parte (cada parte nomeada em uma cor, com legenda).
- Rótulos das partes desenhados sobre a imagem, para o Claude ligar o que vê ao nome no script.

### Inspect numérico

`inspect` devolve JSON curto, por parte e para o modelo inteiro:

- caixa delimitadora, volume e proporções entre partes (ex.: cabeça = 0.18 da altura);
- espessura mínima de parede e onde ela ocorre, comparada, na altura alvo informada, a um limite de impressão (1,2 mm por padrão, pensado para FDM e configurável);
- partes que não se tocam, com a distância do vão;
- regiões de curvatura acima de um limite (vincos indesejados);
- simetria: desvio máximo entre os lados espelhados;
- contagem de triângulos, estado manifold e, opcionalmente, um mapa de saliências sem suporte (overhangs) para uma direção de impressão.

### Diff entre versões

Cada `eval` gera uma revisão. `diff(rev_a, rev_b)` devolve o render lado a lado e o que mudou nas métricas, para o Claude saber se a última alteração ajudou.

## Visualizador ao vivo (barro-viewer)

O visualizador é opcional e só de leitura. Ele mostra ao vivo o que o Claude está modelando e, desde a fase 0, é a principal ferramenta para testar o próprio motor. O núcleo continua headless: sem a flag, nada muda.

### Como funciona

- `barro-mcp --viewer` ou `barro run --viewer` abre uma página local em `localhost:7777`.
- O `barro-core` publica eventos num canal `tokio::sync::broadcast`: eval iniciado e concluído, revisão criada, erro, métricas. O visualizador só assina esse canal; o core não sabe que ele existe.
- O navegador recebe os eventos por WebSocket e baixa a malha de pré-visualização de cada revisão (GLB leve, gerado em baixa resolução).
- A página e o three.js vão embutidos no binário (`rust-embed`), então funciona offline e sem build de frontend separado.

### O que mostra

| Painel | Conteúdo | Fase |
| --- | --- | --- |
| Viewport 3D | revisão atual, orbitável, cor por parte nomeada | 0 |
| Log | script de cada eval, tempo de avaliação, erros com linha e parte | 0 |
| Linha do tempo | revisões, com comparação lado a lado | 2 |
| Métricas | saída do `inspect`, silhueta e mapa de curvatura | 2 |

### Uso para testar o motor

- **Modo watch:** `barro run cena.barro --viewer --watch` reavalia ao salvar o arquivo (crate `notify`). Dá para depurar primitivas e blends à mão, sem passar pelo Claude.
- **Overlays de depuração:** grade de avaliação, células da octree, normais e caixas delimitadoras por nó do grafo.
- **Tempos por revisão:** eval, malha e render, para conferir com os benchmarks.

### Desempenho

O canal não é o gargalo: WebSocket em localhost tem latência abaixo de 1 ms e transfere centenas de MB/s. O que pode atrasar é gerar a malha no motor e o volume enviado, e o plano limita os dois.

Estimativas de ordem de grandeza, a confirmar nos benchmarks (posição e normal em `f32`, índices em `u32`, cerca de 25 bytes por triângulo):

| Malha de pré-visualização | Tamanho bruto | Envio local | Montagem e upload na GPU |
| --- | --- | --- | --- |
| 50 mil triângulos | \~1,2 MB | \~2–5 ms | \~5 ms |
| 200 mil triângulos | \~5 MB | \~10–20 ms | \~15 ms |
| 1 milhão de triângulos | \~25 MB | \~50–100 ms | \~60 ms |

Estratégias, por fase:

- **Binário, não JSON (fase 0).** Eventos pequenos em JSON; malhas em frames binários lidos direto num `ArrayBuffer`.
- **Só a versão mais recente (fase 0).** Vários `eval`s seguidos descartam os intermediários; o visualizador nunca acumula fila.
- **Prioridade baixa (fase 0).** A malha do visualizador roda numa thread separada e nunca atrasa a resposta do MCP ao Claude.
- **Orçamento fixo (fase 1).** A pré-visualização tem no máximo \~200 mil triângulos, seja qual for o tamanho do modelo; o detalhe total fica só para o `export`.
- **Refinamento progressivo (fase 1).** Primeiro uma versão 64³, quase instantânea, depois a refinada.
- **Compressão (fase 2).** Codificação `meshopt` e quantização reduzem o envio de 3 a 5 vezes.
- **Remalhar só o que mudou (fase 2).** A malha é dividida em blocos de 32³; uma edição local remalha e reenvia só os blocos que tocam a caixa da parte alterada.
- **Raymarching na GPU do navegador (fase 3).** O motor envia o bytecode da SDF (poucos KB) e o navegador renderiza em WGSL, sem malha. O envio fica praticamente constante e a atualização é imediata; o custo passa para a GPU e cresce com o número de partes, contido por uma BVH simples. A malha continua disponível como modo alternativo.

Uma janela nativa (wgpu ou egui) economizaria só a cópia, de 10 a 50 ms, e complicaria o uso em container e em máquinas remotas. Por isso o navegador fica.

### Limitação em ambientes remotos

O visualizador só é alcançável por um navegador na mesma máquina do MCP. Quando o MCP roda num ambiente remoto, como um container na nuvem, a página em `localhost:7777` não chega ao navegador da pessoa, a menos que o ambiente exponha essa porta. O modelo e o export não são afetados, e o agente continua vendo os renders pela ferramenta `view`.

O agente fica ciente e avisa a pessoa:

- o campo `instructions` do servidor MCP descreve a limitação, em termos genéricos ("quando o navegador da pessoa não alcança esta máquina");
- a primeira resposta de uma sessão com `--viewer` traz o endereço do visualizador e a mesma ressalva, para o agente repassar;
- nesse caso, o agente envia à pessoa os renders do `view` no lugar do acompanhamento ao vivo.

### Fora do escopo

- Editar o modelo no navegador (gizmos, arrastar vértices). Isso duplicaria o Blender.
- Ideia para depois, sem fase definida: comentários por parte que voltam ao Claude como contexto.

## Servidor MCP, CLI e skill

O mesmo núcleo é exposto de três formas. O MCP é a principal, porque mantém o estado da cena entre chamadas.

### Ferramentas MCP (cinco, com descrições curtas)

| Ferramenta | Faz | Devolve |
| --- | --- | --- |
| `eval` | executa um trecho de DSL na cena atual, com rollback se falhar | revisão nova, partes criadas, avisos |
| `view` | renderiza a cena ou uma parte | PNG multi-vista |
| `inspect` | mede a cena ou uma parte | JSON de métricas |
| `history` | lista revisões, volta para uma ou mostra o diff | revisão ativa, diff |
| `export` | gera malha e grava o arquivo | caminho, triângulos, estado manifold |

Transporte stdio com a crate `rmcp` (SDK oficial em Rust). Configuração no Claude Code:

```
claude mcp add barro -- barro-mcp
```

### Persistência e arquivos

O MCP grava só na própria pasta, e o agente decide o destino final de cada arquivo.

| O quê | Como |
| --- | --- |
| Cena (`.barro`) | devolvida como texto pelo MCP; o agente grava no repositório ou cola no chat. Para reabrir, envia o conteúdo num `eval` |
| Malhas (STL, 3MF, GLB, OBJ) | gravadas na pasta do MCP: temporária por padrão, ou a indicada em `--out-dir`. O `export` devolve o caminho e avisa que a pasta temporária pode ser limpa |
| Salvamento automático | a cada `eval`, o script atual da cena é gravado na pasta da sessão, para retomar depois de uma queda |
| Proteção | o MCP nunca escreve fora da pasta dele |

**Requisito de ambiente.** O Barro foi feito para agentes com acesso ao computador onde o MCP roda. Sem esse acesso, o agente ainda modela, vê os renders e recebe a cena como texto, mas não consegue entregar as malhas: a pessoa precisa abrir a pasta à mão. Os avisos descrevem a capacidade ("agentes que não têm acesso ao computador") e nunca citam um produto, para valerem em qualquer aplicativo ou provedor. O aviso aparece em três lugares:

- no campo `instructions` do servidor MCP, que o agente lê ao conectar;
- na resposta do `export`, que traz o caminho e diz que o arquivo precisa ser copiado por quem tem acesso à pasta;
- no `SKILL.md` e no README, na seção de requisitos.

Um link de download para MCP hospedado remotamente fica como melhoria futura.

### CLI

`barro run modelo.barro --view out.png --export out.glb` para uso em scripts e CI, e `barro spec` imprime a referência da linguagem.

### Skill para o Claude Code

Um `SKILL.md` com o fluxo recomendado: começar pelo esqueleto e pelas massas grandes, verificar silhueta, só então adicionar junções finas e detalhe. Inclui tabelas de proporção de referência (humano, quadrúpede, cartoon) em unidades relativas.

### Distribuição

Binário nativo via `cargo install` e releases do GitHub. Na fase 4, build WASM publicado no npm para uso com `npx`, sem instalação.

## Projeto irmão (futuro)

Rig, pesos de skin, UV, texturas, materiais e animação ficam para um projeto irmão, com servidor MCP próprio, provisoriamente chamado Sopro. Ele só será planejado depois que este MCP estiver completo e em uso.

Até lá, a regra para quem desenvolve este motor, pessoas ou agentes, é não antecipar a troca de dados entre os dois. Nenhum campo, crate ou decisão de design entra aqui só porque o projeto irmão talvez precise. O formato será desenhado a partir do motor pronto.

## Roadmap

A ferramenta já é útil ao fim da fase 1, depois de cerca de 5 semanas de trabalho. As estimativas consideram uma pessoa em tempo parcial com a ajuda do Claude Code, e devem ser revistas ao fim de cada fase.

O MVP fica utilizável em 5 semanas e a v1.0 em cerca de 13. Cada fase só termina quando o critério de saída é atingido.

| Fase | Duração | Entregas | Critério de saída |
| --- | --- | --- | --- |
| 0 · Fundação e visualizador | 2 semanas | workspace Cargo, CI, smin, esfera, elipsoide, render na CPU e Surface Nets básico; barro-viewer v0 com viewport 3D orbitável, log de cada eval e modo watch | duas esferas fundidas aparecem no visualizador sem artefatos |
| 1 · MVP | 3 semanas | DSL v0 com sweep, ellipsoid, capsule, blend, carve, flat\_base, mirror\_x e âncoras relativas; export STL, 3MF, GLB e OBJ em mm; MCP com eval, view e export | o Claude Code modela um cogumelo e um peixe sem ajuda humana |
| 2 · Feedback e qualidade | 3 semanas | inspect, multi-vista com silhueta e curvatura, history e diff, também no visualizador; checagens de impressão (parede, partes soltas, overhangs), hollow, SKILL.md e eval de agente | 70% dos scripts sem erro na primeira tentativa e uma figura feita pelo Claude impressa sem reparos |
| 3 · Escultura | 3 semanas | brushes (inflate, flatten, pinch, crease), noise, twist, bend e taper; Dual Contouring, remesh, decimação, octree com poda e raymarching WGSL no visualizador | a nota de forma sobe 0,5 ponto nos 20 pedidos e a mão com cinco dedos renderiza em menos de 2 s |
| 4 · Distribuição | 2 semanas | build WASM publicado no npm, documentação e galeria de exemplos | release 1.0 |

A fase 2 vem antes da escultura de propósito: sem o ciclo de feedback, não dá para medir se as primitivas novas ajudam o Claude. A topologia de quads para modelos de jogos saiu do roadmap e fica como melhoria futura.

## Testes e avaliação de qualidade

Há duas perguntas diferentes a testar: o motor está correto, e o Claude consegue usá-lo bem.

### Correção do motor

- **Unitários:** cada primitiva comparada com a SDF analítica conhecida; `smin` com `k = 0` igual a `min`.
- **Propriedade (`proptest`):** a SDF nunca superestima a distância (condição para o raymarch não atravessar a superfície); malhas geradas sempre manifold.
- **Snapshot (`insta`):** renders de um conjunto fixo de cenas comparados por diferença de pixels, com tolerância.
- **Benchmarks (`criterion`):** tempo de `eval` + `view` e de `export` por cena de referência.
- **Paridade da gramática:** um corpus de scripts válidos e inválidos que o parser e a gramática `.gbnf` precisam aceitar ou rejeitar do mesmo jeito.

### Uso pelo Claude (eval de agente)

Um conjunto de 20 a 30 pedidos fixos ("um gato sentado", "uma mão aberta", "um cogumelo estilizado", "um peixe") rodados pelo Claude Code com a ferramenta. Para cada rodada se mede:

- taxa de scripts que avaliam sem erro na primeira tentativa;
- número de iterações até o Claude declarar o modelo pronto;
- tokens gastos por modelo;
- nota humana de 1 a 5 para forma e suavidade, com as imagens lado a lado entre versões da ferramenta; a partir da fase 2, também a impressão real de uma figura de referência.

Esse eval é o que decide mudanças na linguagem: uma sintaxe nova só entra se melhorar essas métricas.

## Riscos e decisões

| Risco | Impacto | Mitigação |
| --- | --- | --- |
| SDF do `sweep` com raio variável lenta ou imprecisa | renders com artefatos, eval lento | começar com cadeia de `cone_capsule` amostrada ao longo da spline; spline exata só se o eval mostrar ganho |
| Blends em cadeia "incham" o volume | formas gordas e sem definição | `k` proporcional ao menor raio envolvido; métrica de volume no `inspect` |
| Claude erra proporções mesmo com referências relativas | modelos estranhos | tabelas de proporção na skill; silhueta no `view` por padrão |
| Malha de Surface Nets pesada e com topologia ruim | arquivos grandes demais para os fatiadores | remesh e decimação na fase 3 |
| Escopo crescer (texturas, rig completo, animação) | projeto não termina | fora do escopo; ficam no projeto irmão, que só começa após a v1.0 |

### Decisões tomadas

- [x] Nome do projeto: **Barro**, com extensão `.barro` e crates `barro-*`.
- [x] Licença: Apache-2.0, com proteção explícita de patentes e compatível com todas as dependências previstas.
- [x] Foco inicial: peças para impressão 3D. Modelos para jogos ficam como melhoria futura.
- [x] Parser: `chumsky`, pela recuperação de erros e pelas mensagens precisas. Se virar problema, troca-se por um parser escrito à mão; só o barro-lang depende dele.
- [x] Unidades: o modelo é sempre relativo. A escala real só existe quando se informa a altura alvo, no `export` e no `inspect`.
- [x] Base plana e peça oca: `flat_base` na fase 1 e `hollow` na fase 2.
- [x] Impressora de referência: FDM como padrão, com limite de parede de 1,2 mm configurável.
- [x] Eixos: Y para cima, X para a direita e a frente em +Z na DSL, no render e no visualizador. O export converte STL e 3MF para Z para cima.
- [x] Semântica da cena: nomes únicos, em que redefinir um nome troca a definição e recalcula os dependentes; o modelo é a parte que nenhuma outra usa; `remove` e `history` para corrigir.
- [x] Persistência e arquivos: a cena volta como texto, as malhas vão para a pasta do MCP, e o agente decide o destino final. O MCP avisa o agente quando ele não tem acesso a arquivos.
- [x] Primitiva `skeleton`: fora da v1. Entra na fase 3 só se o eval de agente da fase 2 mostrar que o Claude erra ao conectar membros ou gasta tokens demais montando corpos.
- [x] Critério da fase 3, em duas partes. Qualidade: nos mesmos 20 pedidos da fase 2, a nota humana média de forma sobe pelo menos 0,5 ponto, com a taxa de scripts sem erro ainda em 70% ou mais. Velocidade: uma mão com cinco dedos avalia e renderiza em menos de 2 s. Os dois números são revistos com os resultados da fase 2.

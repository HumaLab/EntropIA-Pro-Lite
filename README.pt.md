# EntropIA — Pro & Lite (monorepo unificado)

**Español:** [README.md](./README.md) · **English:** [README.en.md](./README.en.md) · **Français:** [README.fr.md](./README.fr.md)

Um único código-fonte que gera **duas variantes** do aplicativo de desktop para pesquisa com corpora documentais: **EntropIA Pro** (IA local e remota) e **EntropIA Lite** (remota, por meio de APIs, exceto o OCR leve, que roda no computador). Ambas são compiladas a partir da mesma árvore, e a variante é definida em tempo de compilação. Foi pensada para pesquisadoras, pesquisadores e equipes que organizam, processam, analisam e escrevem a partir de coleções de imagens, PDF e áudio.

O EntropIA organiza coleções, processa imagens, PDF e áudio, e enriquece os resultados com OCR, transcrição, busca, embeddings, entidades e triplas semânticas.

## As duas variantes

| Aspecto | **EntropIA Pro** | **EntropIA Lite** |
| --- | --- | --- |
| **OCR** | OCRL local com `PP-DocLayoutV3` + `PP-OCRv5 Latin`, incluído na base de IA, ou, à escolha, o motor do Lite (`PP-DocLayoutV4` + `PP-OCRv6 Tiny`, pacote de 67 MiB baixado uma única vez) (Light) + `PaddleOCR-VL` (Python ou `1.6 GGUF` em GPU), `GLM-OCR` local (GPU NVIDIA, AMD, Intel ou Apple) ou `GLM-OCR` remoto (High); corretor visual local `Qwen3-VL` | OCRL local com `PP-DocLayoutV4` + `PP-OCRv6 Tiny`, pacote de 67 MiB baixado uma única vez (Light) + `GLM-OCR` remoto (High) |
| **Transcrição** | `Parakeet TDT` ou `faster-whisper` locais (diarização opcional com `Sortformer`) + `AssemblyAI` | `AssemblyAI` |
| **LLM / NER / RAG** | `Gemma 4` local (`gemma-4-E2B-it-Q4_K_M.gguf`, CPU ou GPU via `llama-server`) + OpenRouter (`openai/gpt-6-luna` por padrão; `google/gemini-2.5-flash-lite` para correção de OCR); `spaCy` local para NER (`es_core_news_md`); reranker local `bge-reranker-v2-m3` (ONNX) | OpenRouter (`openai/gpt-6-luna` por padrão; `google/gemini-2.5-flash-lite` para correção de OCR; reranker `cohere/rerank-4-fast`) ou um servidor próprio compatível com OpenAI; Vercel AI Gateway como alternativa opcional |
| **Embeddings** | `BGE-M3` local (ONNX) + OpenRouter (`baai/bge-m3`) | OpenRouter (`baai/bge-m3`) |
| **Runtime ML nativo** | Sim (baixado automaticamente ao iniciar; pack CUDA opcional para GPU NVIDIA com ≥ 8 GB de VRAM) | Não |
| **Instaladores** | Windows: NSIS + MSI (GitHub) · MSIX (Store, script local) · Linux: DEB (GitHub) | Windows: NSIS + MSI (GitHub) · MSIX (Store) · macOS: DMG universal (GitHub) · Linux: DEB (GitHub) |
| **Identificador Tauri** | `com.entropia.pro.desktop` | `com.entropia.lite` |
| **Identidade MSIX da Store** | `CONICET.EntropIAPro` | `CONICET.EntropIALite` |
| **Compilação** | `--features local-ml` + `VITE_LOCAL_ML=1` | features lean por padrão + `VITE_LOCAL_ML=0` |

O **Pro** executa a IA no computador por padrão (*offline-first*) e permite habilitar provedores remotos na Configuração; os modos `auto` recorrem a uma alternativa quando cabível. O **Lite** usa provedores remotos (OpenRouter, AssemblyAI e GLM-OCR, com Vercel AI Gateway como alternativa opcional ao OpenRouter), exceto o OCRL, que lê no computador com um pacote baixado uma única vez e com consentimento (67 MiB): sem modelos no instalador nem runtime de Python, com instalador reduzido e distribuição pela Microsoft Store.

## Guia rápido

- **Manual do usuário:** [Manual do usuário](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.pt.html) — guia completo de uso do Lite e do Pro em português, também disponível em [espanhol](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html), [inglês](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.en.html) e [francês](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.fr.html). Dentro do aplicativo, o chat de ajuda responde a partir da edição do manual no idioma da interface.
- **EntropIA Pro:** Windows x64 (`.exe` NSIS e `.msi`) e Linux x64 para Ubuntu 22.04 ou posterior (`.deb`). Nos dois sistemas, o runtime local de IA é baixado automaticamente ao iniciar —um aviso mostra o progresso e permite pausar ou tentar de novo— e, em seguida, as dependências de IA são instaladas a partir do seu wheelhouse local. Em computadores com GPU NVIDIA (≥ 8 GB de VRAM), é possível usar o pack CUDA opcional. Disponíveis nas [Releases do repositório](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
- **EntropIA Lite:** Windows x64 na [Microsoft Store](https://apps.microsoft.com/detail/9N328K9L95JD) ou em `.exe`/`.msi`; macOS (Apple Silicon e Intel) em `.dmg` universal; Linux x64 (Ubuntu 22.04 ou posterior) em `.deb`. Todos disponíveis nas [Releases do repositório](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
  - **macOS:** requer **macOS 13.3 Ventura ou posterior** (o aplicativo usa o motor do sistema, e o visualizador de PDF requer o do Safari 16.4 ou superior). O `.dmg` tem assinatura ad-hoc e não é notarizado pela Apple. Na primeira abertura, abra **Ajustes do Sistema → Privacidade e Segurança** e selecione **Abrir Mesmo Assim**.
  - **Linux:** as chaves de API são guardadas no chaveiro do sistema (`gnome-keyring` ou `KWallet`). O Ubuntu desktop o inclui por padrão; em instalações mínimas, é preciso instalar o `gnome-keyring` e configurar um chaveiro padrão.
- **Instaladores de Windows no GitHub (`.exe`/`.msi`, Pro e Lite):** são distribuídos sem assinatura Authenticode. O Windows SmartScreen mostra «O Windows protegeu o computador»: selecione **Mais informações → Executar assim mesmo**. Alguns antivírus podem atrasar ou bloquear a primeira execução. No Lite, a versão da Microsoft Store tem assinatura da loja e evita esses avisos. Detalhes em [CODE_SIGNING.md](./CODE_SIGNING.md) (em espanhol).

## Desenvolvimento

### Requisitos

- Node.js 22+ e pnpm 9
- Rust 1.94.0 (fixado em `rust-toolchain.toml`) e toolchain MSVC no Windows

### Instalação

```bash
git clone git@github.com:HumaLab/EntropIA-Pro-Lite.git
cd EntropIA-Pro-Lite
pnpm install --frozen-lockfile
```

### Manual do usuário

As fontes do manual (Markdown em espanhol `*.md`, inglês `*.en.md`, português `*.pt.md` e francês `*.fr.md`, além do gerador) ficam em `manual/` e são publicadas automaticamente no GitHub Pages por meio de `.github/workflows/manual-pages.yml`. Para gerá-lo localmente:

```bash
python manual/manual-usuario/build_html.py --out _site
```

(Requer `pip install -r manual/manual-usuario/requirements.txt`.)

### Executar e compilar cada variante

Os comandos do Tauri são executados a partir de **`apps/desktop/`** (ou da raiz, com `pnpm --filter @entropia-pro/desktop exec tauri ...`), já que a CLI do Tauri está instalada no workspace de desktop. A variante é definida por três elementos: a feature do Cargo (`local-ml` explícita para o Pro; default lean para o Lite), a variável de frontend `VITE_LOCAL_ML` e, no Lite, o arquivo de configuração `tauri.lite.conf.json`.

> [!WARNING]
> **Perfil de desenvolvimento (`ENTROPIA_DEV_PROFILE`):** por padrão, `tauri dev` abre o mesmo arquivo compartilhado (`com.entropia.shared`) que o aplicativo instalado e acessa a sua sessão de sincronização no chaveiro do sistema. Antes de testar migrações ou mudanças de dados em desenvolvimento, defina `ENTROPIA_DEV_PROFILE=<nome>` para isolar os dados e desativar a sincronização. Veja o guia completo em [CONTRIBUTING.md](./CONTRIBUTING.md) (em espanhol).

**EntropIA Pro** (compila o MNN a partir do código-fonte na primeira execução; no Windows leva cerca de 30 minutos):

```powershell
# 1. Só para gerar instaladores: compilar o conector sidecar para o target atual
node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-pc-windows-msvc --variant pro

# 2. Executar ou compilar a partir de apps/desktop
cd apps/desktop
$env:VITE_LOCAL_ML='1'
pnpm exec tauri dev   --features local-ml
pnpm exec tauri build --features local-ml --config src-tauri/tauri.connector.pro.conf.json --bundles nsis,msi
```

No Linux x64, para construir o `.deb` do Pro é preciso executar primeiro `bash scripts/fetch-pdfium.sh linux-x64` e `node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-unknown-linux-gnu --variant pro`, e depois compilar com `--config src-tauri/tauri.pro.linux.conf.json --config src-tauri/tauri.connector.pro.conf.json --features local-ml --bundles deb`.

**EntropIA Lite** (variante lean; também compila o MNN, usado pelo OCRL):

```powershell
# 1. Só para gerar instaladores: compilar o conector sidecar para o target atual
node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-pc-windows-msvc

# 2. Executar ou compilar a partir de apps/desktop
cd apps/desktop
$env:VITE_LOCAL_ML='0'
pnpm exec tauri dev   --config src-tauri/tauri.lite.conf.json
pnpm exec tauri build --config src-tauri/tauri.lite.conf.json --config src-tauri/tauri.lite.windows.conf.json --config src-tauri/tauri.connector.conf.json --bundles nsis,msi
```

Pontos-chave de compilação e desenvolvimento:

- **Conector MCP nos instaladores:** a configuração base não inclui o `entropia-agent-connector`. Todo instalador deve compilar antes o sidecar com `node apps/desktop/scripts/build-agent-connector.mjs --target <triple>` (acrescentando `--variant pro` no Pro) e passar `--config src-tauri/tauri.connector.conf.json` (Lite) ou `--config src-tauri/tauri.connector.pro.conf.json` (Pro). Sem esse passo, os assistentes externos não conseguem se conectar.
- **Overlay de Windows no Lite:** `tauri.lite.windows.conf.json` exclui dos instaladores de Windows os recursos exclusivos do Pro (`uv`, modelos, `runtime-pack`, scripts Python). Sem esse arquivo o instalador compila, mas ocupa cerca de 100 MB a mais.
- **Invocação do Tauri:** use sempre **`pnpm exec tauri`** (e não `pnpm tauri … -- …`), porque o pnpm consome o primeiro `--` e altera o repasse de argumentos ao Cargo.
- **Desenvolvimento junto ao `EntropIA-Agent`:** por padrão, nenhum repositório irmão é observado. Para ativar o recarregamento a quente sobre um checkout local do `EntropIA-Agent`, execute `pnpm exec tauri dev --config '{"build":{"additionalWatchFolders":["../../../../EntropIA-Agent/src"]}}'` (caminhos relativos a `apps/desktop/src-tauri`).
- **Features do Cargo:** o Lite é a configuração lean padrão; não passe `--features local-ml` junto com `tauri.lite.conf.json`.
- **Variável `VITE_LOCAL_ML`:** no PowerShell, `$env:VITE_LOCAL_ML` **persiste durante toda a sessão**; é preciso atualizá-la a cada troca de variante ou abrir um terminal novo. No bash, ela é colocada antes do comando (`VITE_LOCAL_ML=0 pnpm exec tauri …`).
- **Arquivo compartilhado:** o Lite usa `com.entropia.lite` e o Pro usa `com.entropia.pro.desktop` (instalações, atalhos e desinstaladores separados), mas **ambos abrem o mesmo arquivo** em `com.entropia.shared` (veja `src-tauri/src/path_utils.rs`). Não devem ser abertos ao mesmo tempo.
- **Pacote MSIX do Lite:** `tauri build` gera `.exe` (NSIS) e `.msi`; o `.msix` para a Microsoft Store é produzido pelo script de reempacotamento (veja *Release e instaladores*).
- **Variáveis de bootstrap no Pro:** com o `runtime-pack` fixture do repositório, uma compilação de release do **Pro** (`--features local-ml`) para Windows ou Linux exige definir `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID` e `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64` com os valores de [`.github/workflows/release.yml`](./.github/workflows/release.yml). **O Lite não exige nenhuma** (sem `local-ml`, a verificação do `build.rs` não é executada), e o `tauri dev` também não.

### Validação

```bash
pnpm lint                                                       # todo o workspace (0 warnings)
pnpm format:check                                               # formatação do código-fonte
pnpm typecheck                                                  # workspace e frontend desktop Pro
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop typecheck   # frontend desktop Lite
pnpm test                                                       # workspace e testes desktop Pro
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop test        # testes desktop Lite
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --features local-ml  # Pro (Rust)
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml                      # Lite (Rust)
```

## Funcionalidades

As duas variantes cobrem os mesmos fluxos principais de pesquisa; a diferença está nos motores de inferência (locais e remotos no Pro, remotos no Lite, exceto o OCRL, que é local nas duas) e nas telas de gestão de modelos e dependências locais, exclusivas do Pro.

- **Início:** tela inicial com atividade recente para retomar, estado do corpus (OCR, embeddings, pendências) e atalhos para Coleções, Chat, Pesquisa e Escrita. Um arquivo novo inclui três coleções de exemplo já analisadas, que não são sincronizadas.
- **Organização do corpus:** coleções, itens e assets locais persistidos em SQLite.
- **Ingestão e exportação:** imagens, PDF (conservando o texto nativo ao importar) e áudio; importação do Internet Archive (busca, coleção ou link, com filtro por tipo de arquivo, registros completos e filas em lotes com verificação, deduplicação e retomada); exportação de uma coleção para JSON (documentos, textos, notas, entidades, layout) e do seu texto para TXT, Markdown, PDF, Word ou CSV.
- **OCR Light e OCR High:** persistência do layout; OCRL local nas duas variantes: no Lite, `PP-DocLayoutV4` + `PP-OCRv6 Tiny`; no Pro ele começa com `PP-DocLayoutV3` (limiar configurável, `0.4` por padrão) + `PP-OCRv5 Latin`, e o motor do Lite pode ser escolhido em Motores; escolha entre OCRL e OCRH nos lotes e, no Lite, também para a Biblioteca (no Pro ela é lida pelo OCRL); `PaddleOCR-VL` (Python ou `1.6 GGUF` em GPU via `llama-server`) e `GLM-OCR` local ou remoto no OCRH, correção visual local com `Qwen3-VL`, correção manual de caixas com reconhecimento por OCRL e rastreamento de procedência para detectar desajustes entre imagem, layout e texto.
- **Transcrição de áudio:** motores locais (`Parakeet TDT`, `faster-whisper`, diarização opcional com `Sortformer`) ou `AssemblyAI`, renomeação de falantes, histórico de versões da transcrição (`Versões anteriores`) e proteção contra a sobrescrita acidental de textos ou transcrições editados manualmente.
- **Correção, resumo e extração semântica:** assistidos por LLM, com um contexto de projeto por coleção compartilhado entre o chat, a pesquisa, a correção e o agente de redação.
- **Entidades, triplas e busca:** entidades com aliases globais e sugestões de unificação, triplas com a frase de origem, NER, FTS e embeddings por documento (RAG).
- **Processamento em lote:** OCR (opcionalmente sobre páginas com texto nativo), embeddings, entidades, triplas, correção de OCR, resumos por página e extração com esquemas próprios (exportável para CSV) em segundo plano, com prioridades, fluxos salvos, novas tentativas por elemento e retomada após fechamentos ou interrupções.
- **Notas, anotações e edição manual:** entidades e triplas podem ser criadas, editadas e excluídas manualmente.
- **Rastreabilidade e auditoria:** estado de cada processo em cada documento (indexação, embeddings, NER, triplas) e histórico de processos auditável (ferramenta, modelo, versões e impressões digitais SHA-256), exportável para JSON.
- **Versões de imagem:** histórico de imagens editadas com escolha da versão ativa e uma revisão de manutenção para reparar inconsistências com o seu layout.
- **Grafo 3D e análise léxica:** grafo 3D configurável das relações (triplas), com salto para o trecho destacado e exportação para GEXF para o Gephi; frases frequentes, colocações G² e árvore de palavras por coleção.
- **Chat de pesquisa:** consultas sobre o corpus, a Biblioteca ou ambos, com título automático em conversas novas e citações interativas que abrem o fragmento referenciado.
- **Pesquisa por etapas (agente):** escolha do modelo, alcance configurável (coleções e/ou Biblioteca), controle de orçamento e relatório final com fontes verificáveis.
- **Biblioteca (Zotero):** sincronização de bibliotecas do Zotero (catálogo, texto de PDF e capturas web, busca híbrida por texto e por significado), anotações sincronizáveis com a Web API do Zotero, visão por obra e reprocessamento de texto danificado com custo estimado.
- **Navegador integrado:** navegador web integrado no Pro e no Lite em todas as plataformas, com abas, captura de páginas inteiras ou de seleções de texto e cópia direta para coleções ou para o Zotero.
- **Escrita:** editor de manuscritos com estrutura, painel de pesquisa e citações ancoradas ao corpus, a trechos da Biblioteca ou ao Zotero local (estilos CSL); agente de redação que nunca sobrescreve sem aprovação; histórico de versões com restauração completa ou por seção; sincronização, manuscritos compartilhados entre contas, envio ao blog de `hlab.com.ar` e exportação para Markdown, HTML ou Word com notas de rodapé e bibliografia.
- **Interface e aparência:** abas estilo navegador (até 4), visão dividida em dois painéis, grade com paginação keyset e miniaturas sob demanda, árvore lateral paginada, seletor **«Usar esta API»** por provedor (permite desativar um provedor sem apagar a sua chave), temas visuais (Escuro, Quente, Claro, Lite, Papel, Floresta e Vibrante), níveis de contraste, presets tipográficos e zoom da interface (75 %–125 % ou `Ctrl +/-/0`).
- **Sincronização, backups e manutenção:** sincronização entre dispositivos (identificadores determinísticos para convergência sem duplicados, incluindo manuscritos, pesquisas concluídas e resultados derivados da Biblioteca quando o servidor anuncia essa capacidade); backups manuais ou programados (diários/semanais) que guardam os últimos *N*; migrações aplicadas em Rust ao iniciar, auditoria de triggers e views e compactação ao fechar.
- **Aviso de atualização (Windows, instalação pela Microsoft Store):** detecta se há uma versão mais nova publicada na Microsoft Store e abre a página correspondente, sem baixar nem instalar nada por conta própria.
- **Assistentes externos por MCP (24 ferramentas):** integração com Claude Code, Codex, OpenCode, Pi ou outros clientes MCP, com configuração em um clique, diagnóstico `--check`, conector incluído em cada instalador, transporte local (loopback e, no Windows, named pipe do usuário) e aprovação explícita no aplicativo para toda operação que gere custo, importe, substitua texto ou exclua dados. Veja [integrations/agents/README.es.md](./integrations/agents/README.es.md) (em espanhol).
- **Chat de ajuda dentro do aplicativo:** responde a partir do manual integrado, inclui respostas locais determinísticas para perguntas frequentes, diagnóstico opcional saneado e acesso a ferramentas MCP com aprovação do usuário.

## Como funciona a flag de variante

A unificação segue um padrão *strangler* sobre o código do Pro: a inferência local fica atrás da feature do Cargo `local-ml` (com a sub-feature `paddle-ocr` para PP-OCRv5 e PaddleOCR-VL), exceto o OCRL, que as duas variantes compilam com MNN. O frontend a espelha com `VITE_LOCAL_ML`.

- **`cargo build --features local-ml`** compila o **Pro** (motores locais e remotos).
- **`cargo build` (padrão)** compila a variante lean **Lite** (remota, exceto o OCRL, que usa MNN/`ocr-rs`), omitindo `ort`/ONNX Runtime, `llama-cpp-2`, `tokenizers`, `parakeet-rs` e o download do runtime assinado.
- O **frontend** lê `VITE_LOCAL_ML`: no Lite, oculta a aba de Dependências, os avisos de runtime e a configuração dos modelos locais exclusivos do Pro, e mostra a marca «EntropIA Lite».
- A **lista de comandos Tauri é idêntica** nas duas variantes; só muda a implementação interna (no Lite, os comandos exclusivos de IA local devolvem respostas saudáveis ou no-op).

A cada push ou pull request, a CI executa `pnpm lint`, `pnpm format:check`, `pnpm typecheck` e `pnpm test` sobre o workspace com o frontend Pro, além do typecheck e dos testes de desktop com `VITE_LOCAL_ML=0`, do `runtime-pack-smoke` junto com os testes unitários dos scripts Python, da compilação do frontend Pro e da auditoria bloqueante de dependências (`pnpm audit --prod --audit-level high` e `cargo audit`). Tanto o ESLint quanto o `svelte-check` falham diante de qualquer aviso. Quando arquivos relevantes de Rust ou Tauri são modificados, são executados o contrato de features no Windows (compilação, `clippy` e testes do Pro), o job `rust-lite-linux` (`rustfmt`, `clippy` e `cargo test`), o job `rust-pro-linux` (`clippy --features local-ml`), a matriz de testes do `agent-connector` nos três sistemas operacionais (Linux, Windows e macOS) e o relatório `rust-quality-report` (incluindo suítes Pester e verificação de formatação/clippy). O workflow **Verify Binaries** (job `Verify binary provenance`) verifica se cada binário registrado no repositório corresponde a `apps/desktop/src-tauri/binary-provenance.json` e às suas fontes upstream.

## Release e instaladores

**Pro — instalador leve e download ao iniciar.** O runtime completo de IA (~2,2 GB em CPU e mais com CUDA) ultrapassa o limite de 2 GiB do NSIS e do WiX no Windows. Por isso, o instalador inclui um fixture mínimo de `runtime-pack` e o aplicativo baixa o runtime real ao iniciar pela primeira vez (fora de desenvolvimento e testes) a partir de uma fonte remota assinada com Ed25519, em partes retomáveis, verificando a assinatura e o SHA-256 antes de confiar no arquivo. O aviso do runtime mostra o avanço e permite pausar ou tentar de novo; ao terminar, as dependências de IA são instaladas automaticamente a partir do seu wheelhouse offline. No Windows e no Linux, o `build.rs` falha fechado se uma compilação de release do Pro (`local-ml`) embutir o fixture sem os metadados de bootstrap incorporados; o Lite não baixa runtime e não executa essa verificação.

Fluxo de release do Pro:

1. **Build Runtime Pack** aceita **4 plataformas**: `windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` e `linux-x86_64-cuda`. Gera um `runtime-pack` novo e o envia como artefato `runtime-archive` (para `windows-x86_64`) ou `runtime-archive-<platform>` (para as outras três plataformas).
2. **Publish Runtime Bootstrap** recebe o `runtime_pack_run_id` correspondente, divide o arquivo abaixo do limite de 2 GiB por asset, envia as partes para a tag `runtime-bootstrap` e publica o `manifest.json` assinado com Ed25519.
3. Ao fazer push da tag `v*`, o workflow **Release** compila NSIS + MSI no Windows e o `.deb` do Pro no Linux, com a URL do manifesto e a chave pública incorporadas ao binário. Antes de compilar, verifica se o manifesto assinado contém uma entrada exata para a versão e a plataforma (`apps/desktop/scripts/check-runtime-bootstrap.mjs`) e interrompe a compilação se ela faltar.

Os detalhes de montagem, testes smoke e manutenção do runtime estão documentados em [`apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md`](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md).

A versão do projeto tem uma única fonte de verdade em `apps/desktop/package.json`. Para atualizá-la, execute `pnpm version:bump x.y.z` (atualiza `Cargo.toml`, `Cargo.lock`, as configurações do Tauri, os manifestos do runtime e o empacotamento MSIX) e valide com `pnpm version:check`.

**Lite — instaladores no GitHub e MSIX para a Microsoft Store.** O job `build-lite` do **Release** compila a variante lean com `--bundles nsis,msi` (incluindo o conector sidecar) e o `attach-lite-installers` anexa o `.exe` (NSIS) e o `.msi` ao release do GitHub. Em paralelo, `repack-store-msix.ps1` usa o executável compilado (`-ExePath`), `pdfium.dll` (`-PdfiumPath`) e `entropia-agent-connector.exe` (`-ConnectorPath`) para reempacotar o MSIX base capturado (`apps/desktop/src-tauri/msix/`), aplicando a identidade `CONICET.EntropIALite` e a versão correspondente. O `.msix` sem assinatura (a Microsoft Store o assina ao publicá-lo) fica como artefato do Actions para o Partner Center, não como asset público do release.

**Pro — MSIX para a Microsoft Store (script local, sem CI).** `apps/desktop/src-tauri/scripts/build-pro-store-msix.ps1` gera um `.msix` sem assinatura a partir do MSI de release (manifesto gerado do zero, sem base capturada); a identidade do Partner Center é recebida por parâmetro e a Microsoft Store assina o pacote ao publicá-lo. Detalhes em [`apps/desktop/src-tauri/msix/README.md`](./apps/desktop/src-tauri/msix/README.md) (em inglês).

**Lite — macOS e Linux.** O job `lite-unix` do **Release** chama o **Lite preview** (`lite-preview.yml`), que constrói o `.dmg` universal e o `.deb` e verifica se o aplicativo inicia corretamente no Ubuntu 22.04, no Ubuntu 24.04 e no macOS (arm64 e Intel). O job `attach-lite-unix` só anexa esses instaladores se todos os testes de inicialização forem bem-sucedidos. O `.dmg` usa assinatura ad-hoc sem notarização. O **Lite preview** também pode ser executado manualmente para obter instaladores de teste sem publicar um release.

- Para testar **apenas** o MSIX do Lite sem compilar o Pro: execute o workflow **Release** com `lite_only=true` (`gh workflow run release.yml -f lite_only=true`).
- O MSIX base só é capturado de novo (VM Hyper-V, processo manual) se a estrutura do pacote mudar (assets ou capacidades); os releases habituais só substituem o executável e atualizam a versão.

## Documentação útil

Os documentos abaixo estão em espanhol, a língua de referência do repositório; vários têm uma edição em inglês com o sufixo `*.en.md`.

| Categoria | Documento | Conteúdo |
| --- | --- | --- |
| **Índice e uso** | [Índice da documentação](./DOCUMENTACION.md) | Mapa completo de toda a documentação em espanhol do repositório. |
| | [Manual de uso](./Manual-de-Uso.md) | Acesso ao manual publicado e às fontes canônicas do manual e das FAQ. |
| **Arquitetura e desenvolvimento** | [Arquitetura](./ARQUITECTURA.md) | Estrutura do monorepo, variantes Pro/Lite, subsistemas e fluxos de dados. |
| | [Guia de contribuição](./CONTRIBUTING.md) | Configuração local, perfil de desenvolvimento (`ENTROPIA_DEV_PROFILE`), validação e fluxo de trabalho. |
| | [Guia de design](./docs/GUIA_DISENO.md) | Tokens visuais, temas, tipografia e convenções de interface. |
| **Integrações e runtime** | [Assistentes externos (MCP)](./integrations/agents/README.es.md) | Conexão de assistentes MCP, ferramentas disponíveis, transporte local e aprovações. |
| | [Recursos de desktop](./apps/desktop/src-tauri/resources/README.md) | Inventário dos recursos empacotados e modelo de `runtime-pack` fixture. |
| | [Manutenção do runtime-pack](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md) | Montagem, testes smoke, bootstrap assinado e atualização de payloads. |
| **Banco de dados** | [SQLite](./SQLite.md) | Esquema, migrações, tabelas de sincronização e inspeção do banco local. |
| | [Diagnóstico do banco de dados](./DATABASE_DEBUGGING.md) | Consultas operacionais para depurar persistência e sincronização. |
| **Segurança, privacidade e licenças** | [Assinatura de código](./CODE_SIGNING.md) | Política de assinatura, canais de distribuição e cadeia de suprimentos dos releases. |
| | [Privacidade](./PRIVACY.md) | Dados locais, atividade de rede, sincronização e controles do usuário. |
| | [Avisos de terceiros](./THIRD_PARTY_NOTICES.md) | Dependências compiladas, modelos de IA, payloads de runtime e política de licenças. |
| | [Licença](./LICENSE) | Licença MIT do projeto. |

---

<p align="center">
  <a href="https://github.com/Gentleman-Programming/gentle-ai">
    <img
      src="https://raw.githubusercontent.com/Gentleman-Programming/gentle-ai/main/docs/assets/brand/built-with-gentle-ai.png"
      alt="Built with Gentle-AI"
      width="25%"
    >
  </a>
</p>

---

**IA local no Pro. APIs remotas e OCRL local no Lite.**

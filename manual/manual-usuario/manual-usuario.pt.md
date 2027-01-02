# EntropIA Pro e Lite

## Manual do usuário

**Versão do EntropIA:** 1.9.1 · **Atualizado:** novembro de 2026 · **Español:** [Manual de usuario](manual-usuario.md) · **English:** [User manual](manual-usuario.en.md)

Para verificar qual versão e qual variante você tem instalada, olhe a barra inferior: o nome do aplicativo diz **EntropIA Pro** ou **EntropIA Lite**.

**Destinado a:** pesquisadores, docentes, estudantes e pessoas que trabalham com documentos, imagens, PDF, áudio e arquivos de pesquisa.

![Captura do EntropIA Lite: uma coleção de fontes com seus documentos e o painel de análise de texto.](images/EntropIA-Coleccion.webp)

Este manual acompanha o percurso completo: **preparar o espaço de trabalho → reunir fontes → obter e revisar texto → buscar e analisar → investigar → escrever com citações → exportar e fazer backup**. Você não precisa configurar todas as funções para começar.

**Um manual para as duas variantes.** O EntropIA é distribuído como **Lite** (a IA por serviços da Internet, exceto o reconhecimento de texto com OCRL, que roda no seu computador) e **Pro** (motores de IA que rodam no seu computador, além dos mesmos serviços remotos como opção). As telas, os botões e os fluxos são os mesmos; muda *quem faz* o reconhecimento de texto, a transcrição e as tarefas de IA. Este manual descreve a base comum e marca as diferenças com quadros **No Pro** ou **No Lite**. O resumo completo está em [Lite e Pro: o que muda](#lite-y-pro).

> **Como ler as imagens.** As capturas mostram o EntropIA Lite com um corpus de exemplo; seus títulos, contagens e resultados serão diferentes, e no Pro algumas telas acrescentam controles dos motores locais. Os recortes estão identificados como «Detalhe» e conservam a interface original. Os diagramas explicam processos, não representam telas. A maioria das capturas corresponde à versão 1.3.0. As do Chat, de Investigar e seu relatório, do Navegador e do detalhe do Zotero são da 1.1.1, porque mostram respostas de IA, páginas web ou uma biblioteca do Zotero que não podem ser reproduzidas com o corpus de exemplo; essas telas não mudaram de forma visível. As novidades da 1.4.0 à 1.9.1 (a correção de caixas do layout, o histórico de processos, as versões de imagens, os aliases de entidades, a aba **Frases**, o chat de ajuda, as abas **Motores** e **Modelos locais** no Pro, entre outras) são descritas sem captura. Na edição web, clique em qualquer imagem para abri-la em tamanho completo em outra aba.

### Escolha o seu percurso

| Quero… | Começar por… |
|---|---|
| Usar o EntropIA pela primeira vez | [Início rápido](#capitulo-1-inicio-rapido). |
| Perguntar ao aplicativo como fazer algo ou o que fazer quando algo falha | [Chat de ajuda](#ayuda-en-la-app). |
| Saber se me convém o Lite ou o Pro, ou o que muda no meu | [Lite e Pro: o que muda](#lite-y-pro). |
| Configurar OCR, áudio ou assistência de IA | [Provedores e configuração](#capitulo-16-configuracion-y-herramientas-generales); no Pro, também [motores locais](#motores-locales-pro). |
| Organizar um acervo e extrair texto | [Coleções](#capitulo-4-crear-y-organizar-un-corpus) e [OCR / transcrição](#capitulo-6-obtener-texto-de-documentos). |
| Trazer livros ou documentos do Internet Archive | [Importar do Internet Archive](#internet-archive). |
| Navegar na web e salvar páginas ou PDF como fontes | [Navegador](#navegador). |
| Encontrar evidências e comparar fontes | [Buscas](#capitulo-7-buscar-informacion), [análise](#capitulo-8-analizar-documentos-y-colecciones) e [Investigação](#capitulo-10-investigacion). |
| Redigir com notas e bibliografia | [Escrita](#capitulo-11-escritura) e [Zotero e Biblioteca](#capitulo-12-zotero). |
| Buscar dentro da minha biblioteca do Zotero | [Biblioteca](#biblioteca). |
| Destacar e comentar os PDF do Zotero | [Anotar os PDF da Biblioteca](#anotaciones-zotero). |
| Recuperar um parágrafo que o OCR cortou ou não detectou | [Corrigir uma caixa do layout](#corregir-cajas). |
| Ver por quais processos um documento passou, com qual ferramenta e modelo | [Histórico de processos](#historial-de-procesos). |
| Deixar que o Claude Code, o Codex, o OpenCode, o Pi, o Antigravity, o Gemini, o GitHub Copilot, o Cursor ou outro assistente MCP consulte meu arquivo | [Assistentes externos (MCP)](#asistentes-externos). |
| Unificar as diferentes formas de escrever um mesmo nome | [Aliases de entidades](#alias-de-entidades). |
| Ver com quais palavras um termo aparece em uma coleção | [Frases e palavras associadas](#frases). |
| Voltar a outra versão de uma imagem que editei | [Versões de uma imagem](#versiones-de-imagen). |
| Conservar ou compartilhar resultados | [Exportar e baixar](#capitulo-17-exportar-y-descargar). |
| Guardar um backup de tudo | [Backups](#copias-de-seguridad). |
| Resolver um problema | [O que faço se…?](#capitulo-19-que-hago-si). |

## Índice

- [1. Início rápido](#capitulo-1-inicio-rapido)
- [2. Introdução ao EntropIA Pro e Lite](#capitulo-2-introduccion-a-entropia-lite)
- [3. Conceitos básicos](#capitulo-3-conceptos-basicos)
- [4. Criar e organizar uma coleção de documentos](#capitulo-4-crear-y-organizar-un-corpus)
- [5. Trabalhar com documentos, páginas e arquivos](#capitulo-5-trabajar-con-documentos-y-assets)
- [6. Obter texto de documentos](#capitulo-6-obtener-texto-de-documentos)
- [7. Buscar informações](#capitulo-7-buscar-informacion)
- [8. Analisar documentos e coleções](#capitulo-8-analizar-documentos-y-colecciones)
- [9. Notas e tópicos](#capitulo-9-notas-y-topicos)
- [10. Investigação](#capitulo-10-investigacion)
- [11. Escrita](#capitulo-11-escritura)
- [12. Zotero e Biblioteca](#capitulo-12-zotero)
- [13. Chat, ajuda e agentes do EntropIA](#capitulo-13-chat-y-agentes-de-entropia)
- [14. Processamento em lote](#capitulo-14-procesamiento-por-lotes)
- [15. Sincronização e nuvem](#capitulo-15-sincronizacion-y-nube)
- [16. Configuração e ferramentas gerais](#capitulo-16-configuracion-y-herramientas-generales)
- [17. Exportar, baixar e fazer backup](#capitulo-17-exportar-y-descargar)
- [18. Exemplos passo a passo](#capitulo-18-ejemplos-paso-a-paso)
- [19. O que faço se…?](#capitulo-19-que-hago-si)
- [20. Dicas e boas práticas](#capitulo-20-consejos-y-buenas-practicas)
- [21. Glossário](#capitulo-21-glosario)
- [Anexo A. Algoritmos de busca](#anexo-a-algoritmos-de-busqueda)

---

<a id="capitulo-1-inicio-rapido"></a>
## Capítulo 1. Início rápido

Se é a primeira vez que você usa o EntropIA, comece por aqui. Neste percurso você vai criar uma coleção, importar um documento, obter o texto dele e encontrar uma palavra dentro do material. Se travar em algum passo, clique na bolha de [ajuda](#ayuda-en-la-app) da barra inferior e pergunte ao aplicativo.

### 1.1. O que vamos fazer

![Percurso rápido: coleção, importação, abertura, texto e busca.](images/01-inicio-rapido-flujo.svg)

Escolha um PDF digitalizado ou uma imagem **PNG ou JPG** que você possa usar como exemplo. Se contiver informações privadas, escolha outro arquivo para testar: no Lite, ao pedir o reconhecimento com **OCRH**, o EntropIA envia a página ou imagem ao serviço GLM-OCR pela Internet.

**Antes de começar:**

- **No Lite**, para reconhecer texto em imagens ou PDF com **OCRH** você precisa de conexão com a Internet e de uma chave de acesso do GLM-OCR. Se ela já estiver configurada, siga para o passo 1. Se não, abra **Configurações → APIs remotas → GLM-OCR**, cole a chave, clique em **Testar conexão** e depois em **Salvar alterações**. A chave é obtida na conta do provedor; o EntropIA não cria essa conta por você. Se você não tem chave, use o **OCRL**: ele lê no seu computador, grátis, depois de baixar uma única vez o seu pacote (67 MiB).
- **No Pro**, na primeira vez que você abre o aplicativo, a base de IA local é baixada automaticamente (um aviso mostra o progresso e permite pausar ou tentar de novo) e depois as dependências são instaladas. Quando termina, você pode reconhecer texto no seu computador com o **OCRL**, que vem com a base de IA do Pro, ou com o **OCRH** conforme o modo escolhido em **Configurações → Motores**. Não é preciso nenhuma chave para o percurso deste capítulo.

Mais detalhes em [Configuração](#capitulo-16-configuracion-y-herramientas-generales) e, para o Pro, em [Motores locais](#motores-locales-pro).

### 1.2. Conhecer a tela principal

![Detalhe do Início, recortado da captura da visão dividida: Continuar, Estado do corpus, Acesso rápido e Atividade recente.](images/EntropIA-Inicio-detalle.webp)

Ao abrir o EntropIA você chega a **Início → Espaço de trabalho**, e não diretamente à lista de coleções. A partir daí você pode:

- **Importar:** abrir **Importar fontes**, escolher uma coleção de destino ou criar uma e selecionar arquivos. Na mesma caixa de diálogo, **Do Internet Archive** traz PDF públicos do archive.org (veja [4.3](#internet-archive)).
- **Recuperar:** começar uma conversa nova no Chat para consultar o corpus. Não restaura arquivos nem backups.
- **Escrever:** criar um manuscrito ou retomar aquele que continua vazio e sem título.
- **Continuar → Retomar:** voltar a trabalhos recentes.
- **Estado do corpus:** consultar quantas coleções e documentos você tem e o progresso de OCR, STT, texto e embeddings. As porcentagens indicam processamento, não exatidão nem cobertura completa de um tema. Se a configuração de embeddings mudou enquanto havia tarefas pendentes, aparece o aviso **N embeddings pausados: a configuração mudou** com o botão **Retomar** para continuar com a configuração atual.
- **Acesso rápido:** entrar em **Coleções**, **Chat**, **Investigação** ou **Escrita**. A **Biblioteca** é aberta pela barra superior.
- **Atividade recente:** abrir documentos modificados recentemente. Se houver um lote ativo, o indicador dele permite ir a **Ver lote**.

Em um espaço vazio, **Comece a usar o EntropIA** oferece **Importar**, **Criar coleção** ou **Experimente com documentos de exemplo**. Para se orientar nas demais telas, reconheça estas áreas:

1. **Barra superior:** abas de trabalho, **Abrir nova aba**, busca geral e acessos a **Início**, **Coleções**, **Biblioteca**, **Navegador**, **Chat de investigação**, **Agente de investigação**, **Laboratório**, **Escrita**, **Visão dividida**, **Banco de dados** e **Configurações**. Os botões que têm apenas um ícone mostram o nome ao passar o cursor. O tema, o idioma e o zoom da interface são ajustados em **Configurações → Aparência**.
2. **Explorador:** coleções e, dentro delas, documentos e páginas ou arquivos. Em uma única tela, fica à esquerda. Na visão dividida, abre por cima do painel ativo.
3. **Área de trabalho:** o que a aba ativa mostra. Pode ser o Início, uma coleção, um documento ou outra ferramenta.
4. **Painéis:** ferramentas que mudam conforme a visualização. Em um documento aparecem **Notas**, **Texto**, **Análise**, **Mapa**, **Busca**, **Layout** (estrutura da página) e **Metadados** (dados descritivos do arquivo).
5. **Barra inferior:** versão e, quando for o caso, estados de sincronização, lotes e notificações. No centro ficam os links para o GitHub e o HLab e, logo acima do logo do GitHub, a **bolha de ajuda** com o logo do EntropIA, que abre o [chat de ajuda](#ayuda-en-la-app).

Ao fechar o EntropIA pode aparecer **Otimizando o arquivo…**: o aplicativo recupera espaço em disco do seu banco de dados. Não desligue o computador; a janela se fecha sozinha ao terminar. Se nesse momento houver outra tarefa usando o banco, a otimização fica para o próximo fechamento.

### 1.3. Criar ou selecionar uma coleção

Uma coleção é o espaço onde você vai reunir fontes de um mesmo projeto, tema ou fundo documental.

![Captura de Coleções: explorador à esquerda, filtro por nome, cartões e botão de nova coleção com pasta e sinal de mais.](images/EntropIA-Colecciones.webp)

1. Em **Coleções**, clique no botão **Nova coleção**. Você também pode usar o botão em forma de pasta com sinal de mais do explorador lateral.
2. Digite um nome em **Nome da coleção**. Por exemplo: `Prensa local, 1930–1940`.
3. Se quiser, adicione uma **Descrição (opcional)**. Você pode deixá-la vazia.
4. Clique em **Criar coleção**.
5. Confira se o novo cartão aparece na tela. Clique no nome dele para abri-lo.

Se já existir uma coleção adequada, abra-a em vez de criar outra.

**Quer testar antes de carregar suas fontes?** Na primeira vez que você abre o EntropIA, ele já traz três coleções de exemplo com material real de Mar del Plata: atas manuscritas do Concejo Deliberante de 1891, fichas de casas e chalés do catálogo de patrimônio da UNMDP e páginas do jornal *La Capital* de 1965 sobre o conflito do filé. Cada documento vem com o texto e a análise já feita —nomes, lugares localizados no mapa, relações, notas e resumo—, assim você pode percorrer todas as visualizações ou rodar um lote sem gastar nada. Os exemplos ficam só nesse computador: não são sincronizados com a sua conta. Quando não precisar mais deles, exclua-os como qualquer coleção; eles não voltam a aparecer sozinhos. Se o espaço estiver vazio e você quiser carregá-los de novo, use **Experimente com documentos de exemplo** no Início.

### 1.4. Importar o primeiro documento

1. Dentro da coleção, clique no botão **Importar documento**. Você também pode arrastar arquivos do gerenciador de arquivos do sistema e soltá-los sobre a coleção.
2. No seletor de arquivos, escolha um ou vários PDF, imagens ou áudios compatíveis e confirme.
3. Espere a importação terminar. A seção **Resumo da importação** mostra o progresso e depois indica quantos arquivos foram importados, ignorados ou falharam.
4. Revise a lista de documentos; o título inicial se baseia no nome do arquivo.
5. Selecione um documento da lista para abri-lo.

Se você importar um único arquivo corretamente a partir de uma coleção, ele pode abrir diretamente. Com vários arquivos ou ocorrências, revise a coleção e o resumo. Não é preciso importá-lo de novo para abri-lo.

A importação **não** executa OCR nem transcreve áudio automaticamente. A única exceção são os PDF que já trazem texto digital legível: esse texto é salvo ao importar como **texto nativo**, sem consultar nenhum serviço. A lista completa de formatos aparece em [Criar e organizar uma coleção de documentos](#capitulo-4-crear-y-organizar-un-corpus).

**Alternativa pelo Início:** clique em **Importar**, escolha **Destino** ou **+ Nova coleção**, preencha o nome se for o caso e clique em **Escolher arquivos**. Para trazer PDF do archive.org, use **Do Internet Archive** ([4.3](#internet-archive)). Para trazer uma pasta inteira, com subpastas, clique em **Escolher pasta** (ou arraste a pasta sobre uma coleção aberta): os arquivos são importados na ordem do caminho, cada subpasta fica como um grupo próprio na coleção e cada documento guarda o seu **Caminho na pasta** (por exemplo `Fondo/Caja 2/f2.jpg`) nos metadados técnicos. Os arquivos ocultos e os de sistema (`Thumbs.db`, `desktop.ini`) são ignorados; uma pasta com mais de 10.000 arquivos é rejeitada inteira. Se você cancelar o seletor de arquivos ou de pasta, a coleção nova não é criada. Ao terminar sem ocorrências, a coleção é aberta; se houve duplicados, arquivos ignorados ou erros, revise o resumo e clique em **Ir para a coleção**. Durante a importação, espere ela terminar antes de fechar.

### 1.5. Abrir o documento

1. Na coleção, selecione o cartão do documento.
2. Para percorrer as páginas ou arquivos associados, use **Página anterior** e **Próxima página** no painel do visualizador ou o explorador lateral.
3. Em imagens e PDF, use os controles de zoom do visualizador para aproximar ou afastar. Se toda a interface parecer pequena, ajuste **Configurações → Aparência → Zoom**; é um ajuste diferente do zoom da página.
4. No painel direito, selecione a aba **Texto** para trabalhar com o texto associado à página aberta.

### 1.6. Obter o texto

Se já houver texto processado —por exemplo, o texto nativo de um PDF digital—, escolha **Texto extraído** para vê-lo. Se a página for uma digitalização ou uma foto, ela ainda não tem texto: é preciso reconhecê-lo.

1. Com um PDF ou uma imagem **PNG/JPG** aberto, escolha **Texto** no painel direito.
2. Clique em **OCRH** para reconhecer as palavras visíveis na página e espere terminar. Também há o **OCRL**, um reconhecimento mais rápido que roda no seu computador, no Lite e no Pro, e funciona sem conexão: no Lite, na primeira vez ele pergunta antes de baixar o seu pacote (67 MiB); no Pro, ele vem com a base de IA do Pro. No Pro, se o seu computador não tiver uma GPU capaz de rodar o GLM-OCR (NVIDIA, ou AMD, Intel ou Apple com 4 GB de memória de vídeo), use o **OCRL**: o OCRH local roda no processador e leva cerca de 15 minutos por página, enquanto o OCRL leva segundos.
3. **No Lite**, o OCRH usa o GLM-OCR pela Internet e precisa de uma chave válida. **No Pro**, o OCRH usa o motor local ou o GLM-OCR conforme o **Modo OCRH** das Configurações. Nos dois casos, clicar em OCRH sempre passa a página pelo motor de OCR, mesmo que ela já tivesse texto nativo, e o substitui.
4. Quando o resultado aparecer, compare-o com a página original.

> O reconhecimento de texto converte as palavras visíveis em texto digital que o EntropIA pode buscar e analisar. A leitura automática pode errar; a página original continua sendo a referência.

### 1.7. Revisar o resultado

- Confirme que o texto corresponde à página selecionada.
- Revise nomes próprios, datas, números e palavras divididas entre linhas.
- Para corrigir à mão, abra **Texto** à direita e expanda **Texto extraído**. A alteração é salva automaticamente.
- Se você usou o **OCRC**, a correção já substituiu o texto. Para voltar ao original, abra **Texto extraído** sobre o visualizador e use **Restaurar OCR original**. Antes de fazer isso, guarde à parte qualquer correção manual que queira manter.

### 1.8. Fazer a primeira busca

1. Digite uma palavra que você veja no texto na busca da barra superior.
2. Espere os resultados aparecerem e escolha o documento correto. A busca geral pode encontrar materiais de coleções diferentes.
3. Para encontrar palavras que já aparecem no texto, escolha **Busca → Buscar por texto semelhante (FTS)**. Essa opção compara palavras; não busca por significado.
4. Se o texto recém-reconhecido não aparecer, abra **Análise** nesse documento e clique em **INDEX** para prepará-lo para a busca. Busque de novo quando terminar.
5. Abra o resultado e confira-o no texto ou na imagem original.

### 1.9. Primeiro fluxo concluído

**Você criou ou escolheu uma coleção → importou um documento → obteve texto → revisou o resultado → encontrou uma palavra.**

Agora você conhece o percurso básico. Para aprofundar cada passo, continue com [organizar suas coleções](#capitulo-4-crear-y-organizar-un-corpus), [OCR e transcrição](#capitulo-6-obtener-texto-de-documentos) e [buscas](#capitulo-7-buscar-informacion).

### 1.10. Início rápido visual

**1. Coleção → 2. Importar → 3. Abrir → 4. Texto/OCRH → 5. Revisar → 6. Buscar**

Se não houver resultados, confira se o texto está salvo e use **Análise → INDEX** para prepará-lo. Se o OCRH falhar, revise a conexão e a chave em **Configurações → APIs remotas** (no Pro, também o **Modo OCRH** em **Configurações → Motores** e o estado dos modelos em **Modelos locais**). A [ajuda](#ayuda-en-la-app) pode ler o diagnóstico e dizer o que está faltando.

<a id="pestanas-y-vista-dividida"></a>

### 1.11. Trabalhar com várias telas

![Captura da Visão dividida: Consulta ao banco de dados à esquerda e Início à direita, cada painel com sua própria aba.](images/EntropIA-Dividida.webp)

Você pode ter até **4 abas**. Cada uma lembra o seu próprio percurso: **← Voltar** em uma não muda as outras.

1. Clique em **Abrir nova aba**, o sinal de mais ao lado das abas. A nova abre no **Início**.
2. Escolha uma aba pelo nome para voltar a essa tela. O nome acompanha o que estiver aberto: uma coleção, um documento ou uma ferramenta.
3. Se houver mais de uma, passe o cursor sobre a aba e clique em **Fechar a aba**. A última não pode ser fechada.
4. Ao chegar a 4, o sinal de mais é desativado e mostra **Limite de quatro abas atingido**.

A **Visão dividida** mostra duas abas ao mesmo tempo:

1. Clique em **Visão dividida** na barra superior.
2. Se ainda não houver 4 abas, o EntropIA abre uma do Início ao lado da atual. Se já houver 4, emparelha a ativa com a vizinha.
3. Arraste a divisão para mudar o tamanho. Cada lado conserva pelo menos 40 % do espaço e uma largura mínima de 640 pixels. Um clique duplo a devolve ao meio. Com o teclado, use as setas.
4. Se a janela ficar estreita demais, só a aba ativa é mostrada; os painéis não se empilham. Amplie a janela para ver os dois de novo. Se você ainda não ativou a divisão, o botão pode ficar desabilitado até haver largura suficiente.
5. Clique de novo em **Visão dividida** para voltar a uma única tela. As duas abas continuam abertas.

Na visão dividida, o explorador não ocupa uma coluna fixa. Abra-o com **Abrir o explorador de documentos**: ele aparece sobre o painel ativo e não encolhe o outro. **Fechar explorador (Esc)** ou a tecla Esc o oculta. Ao mudar de aba ou sair de Coleções, ele também se fecha.

Se a janela se estreitar e só a aba ativa ficar visível, o explorador recupera o comportamento lateral de tela única.

A **Escrita** só pode estar aberta em uma aba. Se você a pedir de outra, o EntropIA leva você à aba que já a tem. Se uma aba chegar à Escrita enquanto outra a está usando, você verá **A Escrita está aberta em outra aba.** e o botão **Ir para essa aba**.

Se você excluir uma coleção, um documento ou uma página, ele desaparece de todas as abas que o tinham aberto.

---

<a id="capitulo-2-introduccion-a-entropia-lite"></a>
## Capítulo 2. Introdução ao EntropIA Pro e Lite

O EntropIA é um aplicativo de desktop para reunir materiais, reconhecer texto, buscar informações, fazer anotações, analisar fontes e redigir a partir dos seus documentos. Há duas variantes, **Lite** e **Pro**, construídas com o mesmo código: compartilham telas, arquivo e fluxos de trabalho (veja [2.3](#lite-y-pro)).

Suas notas e arquivos são guardados neste computador. **No Lite**, para reconhecer texto com OCRH, transcrever áudio e usar as funções de inteligência artificial, o EntropIA se conecta pela Internet a outros serviços, que precisam de uma chave de acesso válida. **No Pro**, essas mesmas tarefas podem rodar no seu computador, sem conexão, com motores locais; os serviços remotos ficam como opção ou reserva.

Um fluxo habitual é:

**Organizar fontes → importar → obter texto se necessário → revisar → buscar ou analisar → registrar notas → redigir → exportar.**

As respostas e os resumos automáticos são ajudas para o trabalho. Confira sempre as citações, nomes, datas e conclusões nas fontes originais. O EntropIA não substitui a leitura crítica nem as regras de citação da sua instituição.

### 2.1. Do que você precisa para cada tarefa

| Tarefa | No Lite você precisa de… | No Pro você precisa de… |
|---|---|---|
| Criar coleções, importar, consultar arquivos locais, fazer anotações e escrever | Nada mais. | Nada mais. |
| Buscar palavras, ver frases frequentes e contar frequências sobre texto já salvo | Nada mais: primeiro é preciso ter o texto. | Igual ao Lite. |
| Reconhecer texto de imagens ou PDF | **OCRL** local, grátis e sem chave; ou **OCRH**: Internet e uma chave do GLM-OCR / z.ai. | **OCRL** ou **OCRH** local, sem conexão; ou o GLM-OCR remoto se você o escolher em **Modo OCRH**. |
| Corrigir uma caixa do layout e reconhecer de novo o seu texto | **OCRL** local, sem conexão nem chave. | Igual ao Lite. |
| Consultar e exportar o histórico de processos de um documento | Nada mais: o histórico fica neste computador. | Igual ao Lite. |
| Transcrever áudios ou ditar | Internet e AssemblyAI; permissão de microfone para ditado. | Transcrição e ditado locais (Parakeet ou Whisper), ou AssemblyAI conforme o **Modo STT**. |
| Corrigir, resumir e extrair entidades e relações | Internet e OpenRouter (ou um servidor compatível com OpenAI, veja [16.1](#capitulo-16-configuracion-y-herramientas-generales)); Vercel AI Gateway como reserva opcional. | O modelo local (Gemma) ou o OpenRouter conforme o **Modo LLM**; corretor local Qwen3-VL para o OCRC; spaCy local para NER. |
| Gerar embeddings e buscar materiais parecidos | Internet e OpenRouter (`baai/bge-m3`). | BGE-M3 local (ONNX) ou OpenRouter, conforme **Embeddings BGE-M3**. |
| Usar o Chat de investigação | Internet e OpenRouter. | O modelo local ou o OpenRouter conforme o **Modo LLM**; reordenação local de passagens com o reranker BGE. |
| Usar Investigar e o agente de Escrita | Internet e OpenRouter. | Igual ao Lite: essas duas ferramentas usam sempre o OpenRouter. |
| Usar o [chat de ajuda](#ayuda-en-la-app) | As perguntas frequentes, nada mais; o resto, a chave do OpenRouter com crédito. | Com o **Modo LLM** em **Local**, o Gemma responde no computador com o manual, sem chave; para que ele execute ações ou leia seus documentos, a chave do OpenRouter. Nos outros modos, igual ao Lite. |
| Importar do Internet Archive | Internet; não é preciso conta nem chave. | Igual ao Lite. |
| Sincronizar e buscar na sua biblioteca do Zotero (**Biblioteca**) | Zotero aberto com comunicação local; OpenRouter para buscar por significado e GLM-OCR para ler PDF digitalizados, ou o OCRL local se você o escolher nas Configurações. | Zotero aberto; o OCRL local para ler PDF digitalizados e o motor de embeddings que você escolheu (local ou remoto). |
| Citar a partir do Zotero | Zotero aberto neste computador e comunicação local habilitada. | Igual ao Lite. |
| Anotar os PDF da Biblioteca e sincronizar as anotações com o Zotero | Internet e uma chave da Web API do Zotero com permissão de escrita na sua biblioteca pessoal. | Igual ao Lite. |
| Conectar um assistente externo (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou outro assistente MCP) | O assistente instalado neste computador, com seu próprio provedor e sua conta. Ler o arquivo não gera gastos nos provedores do EntropIA. | Igual ao Lite. |
| Sincronizar entre computadores | Internet e uma conta de sincronização. É opcional. | Igual ao Lite. |
| Fazer backups | Uma pasta com espaço, de preferência em outro disco. | Igual ao Lite. |

As contas de provedores e a conta de sincronização são independentes. O uso de serviços remotos pode ter custos ou limites do provedor; uma chave não equivale a uso ilimitado. **O Lite não instala os motores locais de IA do Pro**; o Pro os baixa e instala na primeira vez que é aberto.

**Requisitos do sistema.**

- O **Lite** é instalado no Windows x64 (Microsoft Store, `.exe` ou `.msi`), no macOS (Apple Silicon e Intel, `.dmg` universal) e no Linux x64 (Ubuntu 22.04 ou posterior, `.deb`).
- O **Pro** é instalado no Windows x64 (Microsoft Store —pacote MSIX `CONICET.EntropIAPro`, com o conector `entropia-pro-agent-connector.exe` e o runtime local em `%USERPROFILE%\.entropia\runtime`—, `.exe` ou `.msi`) e no Linux x64 (Ubuntu 22.04 ou posterior, `.deb`). Precisa de vários GB livres para a base de IA (cerca de 2,2 GB) e os modelos que você baixar; alguns motores opcionais —GLM-OCR local, PaddleOCR-VL 1.6 GGUF em GPU e o corretor Qwen3-VL— exigem ou aproveitam uma GPU (NVIDIA, AMD, Intel ou Apple com pelo menos 4 GB de memória de vídeo para o OCRH e 6 GB para a IA de texto e o corretor).
- **macOS:** o instalador pede o **macOS 13.3 Ventura ou posterior**. O EntropIA é exibido com o motor do Safari que vem no seu Mac, e o visualizador de PDF precisa do Safari 16.4 (que chega com o 13.3): em versões anteriores, os PDF não abrem.
- **Linux:** as chaves são guardadas no chaveiro do sistema (gnome-keyring ou KWallet); em instalações mínimas, instale o `gnome-keyring` e crie um chaveiro padrão.
- **Windows:** os instaladores do GitHub não são assinados; o SmartScreen mostra «O Windows protegeu o computador» e é possível continuar com **Mais informações → Executar assim mesmo**. As versões da Microsoft Store (Lite e Pro) são assinadas. O EntropIA usa o **Microsoft Edge WebView2** para mostrar a interface; se ele não estiver instalado no computador, aparece um aviso indicando como instalá-lo antes de abrir o aplicativo.

O Lite e o Pro abrem **o mesmo arquivo** de trabalho (a pasta `com.entropia.shared`, veja [17.3](#copias-de-seguridad)): se você instalar os dois no mesmo computador, ou passar de um para o outro, verá as mesmas coleções, documentos e manuscritos. Feche um antes de abrir o outro. Eles também compartilham as configurações: se você abrir o Pro sobre um arquivo configurado pelo Lite, o **Início** mostra uma vez **Este arquivo usa serviços na nuvem** e oferece passar para local o ditado e, se detectar uma GPU compatível (pelo menos 4 GB de VRAM para o OCRH e 6 GB para a IA de texto), o OCRH e a IA de texto. **Usar os motores locais** os muda; **Continuar na nuvem** os deixa como estão. Os embeddings não são oferecidos: mudar de provedor recalcula o arquivo inteiro. Qualquer modo pode ser alterado depois em **Configurações → Motores**.

### 2.2. Preparar uma sessão de trabalho segura

1. Guarde uma cópia externa das fontes originais e configure os [backups](#copias-de-seguridad) automáticos.
2. Configure apenas o provedor de que você precisa e teste com um arquivo não sensível.
3. Importe uma amostra pequena e confira o texto antes de processar muitas páginas.
4. Antes de fechar, espere as tarefas importantes terminarem e a Escrita indicar **Salvo**.
5. Exporte os resultados que você precisa conservar fora do EntropIA. A exportação e a sincronização têm alcances diferentes; veja o [capítulo 17](#capitulo-17-exportar-y-descargar).

<a id="lite-y-pro"></a>
### 2.3. Lite e Pro: o que muda

As duas variantes têm as mesmas telas, o mesmo arquivo e os mesmos fluxos: coleções, visualizador, notas, buscas, análise, Chat, Investigar, Escrita, Biblioteca, Navegador, lotes, sincronização, backups, assistentes externos e chat de ajuda. O que muda é **onde a IA roda**:

| Tarefa | **EntropIA Lite** | **EntropIA Pro** |
|---|---|---|
| OCR rápido (**OCRL**) | PP-DocLayoutV4 + PP-OCRv6 Tiny, no computador: encontra os blocos da página e lê o texto. É baixado uma única vez (67 MiB), depois de perguntar. | PP-DocLayoutV3 + PP-OCRv5 Latin, no computador: vem com a base de IA do Pro, sem outro download. Em **Motor OCRL** você também pode escolher o motor do Lite, mais rápido, com o mesmo download. |
| OCR de alta precisão (**OCRH**) | GLM-OCR remoto (z.ai). | **Modo OCRH**: local (**GLM-OCR local** ou **PaddleOCR-VL 1.6 GGUF** em GPU, ou **PaddleOCR-VL** em CPU), GLM-OCR remoto ou **Automático**. |
| Correção de OCR (**OCRC**) | OpenRouter. | OpenRouter ou o corretor local **Qwen3-VL**: com o **Modo LLM** em **Local** ou **Automático**, ele é preferido automaticamente quando está instalado e há GPU com ≥6 GB de VRAM (mesmo que você tenha chave do OpenRouter). |
| Transcrição (**STT**) | AssemblyAI. | **Modo STT**: local (Parakeet TDT ou Whisper, com detecção de falantes opcional), AssemblyAI ou **Automático**. |
| Resumos, relações, esquemas e Chat | OpenRouter (ou um servidor compatível com OpenAI), com o Vercel como reserva opcional. | **Modo LLM**: modelo local Gemma (llama.cpp), OpenRouter ou **Automático**. |
| Investigar e agente de Escrita | OpenRouter. | OpenRouter (igual ao Lite). |
| Entidades (**NER**) | OpenRouter. | spaCy local, ou OpenRouter. |
| Embeddings | OpenRouter (`baai/bge-m3`). | BGE-M3 local (ONNX) ou OpenRouter. |
| Reordenação de passagens do Chat | `cohere/rerank-4-fast` via OpenRouter. | Reranker BGE v2 M3 local. |
| Abas exclusivas em Configurações | Não aparecem (13 abas). | **Motores** (inicial) e **Dependências de IA** (15 abas no total). |
| Instalação | Instalador pequeno, sem modelos. Windows, macOS e Linux. | Instalador leve; a base de IA (cerca de 2,2 GB) é baixada automaticamente ao iniciar. Windows (`.exe`, `.msi`, Microsoft Store) e Linux (`.deb`). |
| Privacidade | Cada tarefa de IA, exceto o OCRL, envia o conteúdo necessário ao provedor. | Com os modos locais, o conteúdo não sai do computador. |

Nas duas, a correção de caixas do layout usa o OCRL no computador, Investigar e o agente de Escrita usam o OpenRouter, e o chat de ajuda usa o OpenRouter para o que não responde no computador (no Pro com o **Modo LLM** em **Local**, quem responde é o Gemma, no computador).

**Qual me convém?** O Lite, se você quer começar rápido, em qualquer sistema, e não se incomoda em pagar o uso dos provedores. O Pro, se você trabalha com material sensível que não pode sair do computador, processa muito volume ou nem sempre tem conexão; em troca, ele precisa de mais disco, de um primeiro download longo e de um computador mais potente.

**Nos modos «Automático» do Pro**, o EntropIA prioriza um motor e recorre ao outro se o primeiro falhar ou não estiver instalado: no **Modo LLM** e no **Modo STT**, primeiro o local; no **Modo OCRH**, primeiro o GLM-OCR remoto e depois o local. Escolha **Local** se você não quiser que o conteúdo saia nunca do computador.

---

<a id="capitulo-3-conceptos-basicos"></a>
## Capítulo 3. Conceitos básicos

| Conceito | O que significa na prática |
|---|---|
| **Coleção** | Um espaço para agrupar materiais de um tema, projeto ou fundo. |
| **Documento** ou **item** | A ficha que aparece em uma coleção para representar um arquivo. Em alguns avisos da interface aparece a palavra «item». |
| **Asset** | Em alguns controles aparece «asset»: refere-se a uma página ou arquivo dentro de um documento. |
| **Corpus** | O conjunto de documentos e coleções que você reúne para trabalhar. |
| **Texto extraído** | Texto digital obtido de uma página, uma imagem ou um áudio. Não é criado sozinho ao importar. |
| **OCR** | Reconhecimento das palavras visíveis em uma imagem ou PDF digitalizado. Com OCRL é feito no computador; com OCRH, no Lite é solicitado pela Internet e no Pro pode ser feito no computador. |
| **Transcrição** | Texto gerado a partir das palavras de um áudio. No Lite é solicitada pela Internet; no Pro pode ser feita no computador. |
| **Metadados** | Dados que descrevem um arquivo, como nome, tipo e outros campos. |
| **Tópico** | Uma etiqueta para classificar um documento, por exemplo `migración` ou `vivienda`. |
| **Nota** | Uma observação de pesquisa associada a um documento ou a uma página. |
| **Busca de texto (FTS)** | Encontra termos e pode incluir variantes de escrita próximas; não interpreta o significado nem busca sinônimos. |
| **Embeddings** | Uma forma de representar o texto para que o EntropIA compare páginas ou arquivos que tratam de temas parecidos. É usada com **EMBED** e **Páginas semelhantes**. |
| **Recuperação** | Seleção de passagens dos seus documentos que o Chat pode usar para preparar uma resposta. |
| **Aba** | Uma tela de trabalho independente. Você pode ter até quatro, e cada uma conserva o seu percurso. |
| **Visão dividida** | Duas abas visíveis ao mesmo tempo, separadas por uma divisão que você pode mover. |
| **Biblioteca** e **obra** | A Biblioteca reúne as referências do Zotero que você sincronizou no EntropIA; cada referência é uma obra, com seus anexos e seu texto. É diferente das suas coleções. |
| **Passagem** | Trecho do texto de uma obra da Biblioteca que uma busca ou o Chat podem mostrar e citar. |
| **Backup** | Pasta com o banco de dados e todos os arquivos do EntropIA, feita à mão ou de forma automática. |
| **Versão** | Estado anterior de um manuscrito que a Escrita guarda para que você possa lê-lo ou restaurá-lo. As imagens também têm [versões](#versiones-de-imagen): o arquivo que cada edição deixa. |
| **Texto nativo** | Texto digital que um PDF já traz. É salvo ao importar, sem OCR; o **OCRH** o substitui se você pedir para reconhecer a página. |
| **Contexto para a IA** | Descrição de uma coleção (tema, período, convenções, grafias de nomes) que o Chat, Investigar, a correção de OCR e o agente de Escrita leem. |
| **Alias** | Uma forma alternativa de um nome (`C. Cuevas`) unida ao seu nome canônico (`Carmela Cuevas`) em todo o arquivo. |
| **Variante** | **Lite** (IA pela Internet, com OCRL no computador) ou **Pro** (IA local mais serviços remotos opcionais). |
| **Chat de ajuda** | Assistente que responde como usar o EntropIA a partir deste manual; é diferente do Chat de investigação. |
| **MCP** | Protocolo com o qual um assistente externo (Claude Code, Codex…) se conecta ao EntropIA para consultar o seu arquivo. |

---

<a id="capitulo-4-crear-y-organizar-un-corpus"></a>
## Capítulo 4. Criar e organizar uma coleção de documentos

### 4.1. Criar, buscar e manter coleções

Em **Coleções** você pode criar um espaço, buscá-lo pelo nome, editá-lo ou excluí-lo.
Os cartões mostram contagens resumidas. Ao abrir uma coleção, o painel de estatísticas ajuda a revisar o conteúdo registrado.

- **Buscar coleções...** filtra os nomes das coleções.
- Em um cartão, use o controle de edição para mudar o nome, a descrição ou o **Contexto para a IA** e **Salvar**. **Cancelar** descarta as alterações do formulário.
- O explorador também permite filtrar coleções, recolher o painel e criar uma nova. Em uma única tela, **Ctrl+B** o oculta ou o mostra. Na visão dividida, ele abre por cima do painel ativo; o uso completo está em [abas e visão dividida](#pestanas-y-vista-dividida).
- Não há controles para ordenar manualmente as coleções.
- Importar outro arquivo cria um documento novo; não há uma ação para anexá-lo a um documento existente.
- Excluir o último documento de uma coleção não exclui a coleção: ela fica vazia e você pode continuar importando nela. Uma coleção só é apagada quando você pede.

> **Atenção:** excluir uma coleção apaga os documentos e os dados associados a ela. Confirme o nome antes de aceitar. Não há uma ação de desfazer: só um [backup](#copias-de-seguridad) anterior permite recuperá-la.

<a id="contexto-ia"></a>
**Contexto para a IA.** Cada coleção pode levar um texto breve que descreve o projeto: tema, período, lugar, convenções de transcrição e a forma correta de escrever os nomes que aparecem (por exemplo, «Atas do Concejo Deliberante de Mar del Plata, 1891. Grafia original. O intendente se chama Pedro Luro»). Ele é lido pelo **Chat de investigação**, por **Investigar** (quando você escolhe coleções à mão), pela **correção de OCR** (OCRC e lotes de correção) e pelo **agente de Escrita**, que usa o da coleção principal do manuscrito. Ajuda o modelo a não «corrigir» grafias de época nem confundir nomes. Vazio, tudo funciona como antes. Ele acompanha a sincronização se você escolheu **Tudo** e, como o resto do prompt, é enviado ao provedor de IA que faz a tarefa.

### 4.2. Importar arquivos

Dentro de uma coleção, clique em **Importar → Importar documentos** ou arraste os arquivos sobre ela. É possível selecionar vários arquivos.

| Tipo | Extensões que podem ser importadas |
|---|---|
| PDF | `.pdf` |
| Imagens | `.png`, `.jpg`, `.jpeg`, `.webp`, `.tiff`, `.tif` |
| Áudio | `.wav`, `.mp3`, `.flac`, `.m4a`, `.aac`, `.ogg`, `.opus` |

O EntropIA não importa diretamente arquivos `.txt`, documentos do Office nem o arquivo JSON exportado de uma coleção. O formato `.opus` permite importar mensagens de voz do WhatsApp ou do Telegram. O fato de um arquivo poder ser importado não significa que ele sirva para reconhecer texto: no Lite, o OCRH reconhece imagens PNG/JPG/JPEG e PDF. No Pro, para transcrever áudio, só o motor local **Whisper** exige o ambiente Python de **Dependências de IA**; o **Parakeet** e o **AssemblyAI** funcionam sem ele.

Cada arquivo importado é guardado como uma cópia neste computador; o original que você escolheu não muda. Um PDF de várias páginas é aberto folha por folha para você escolher qual consultar. Se uma página do PDF traz texto digital de qualidade suficiente, esse texto é salvo no momento como **texto nativo** e já pode ser buscado; as páginas digitalizadas ficam sem texto até você pedir OCR. As fotos de câmera são exibidas na posição correta conforme a orientação EXIF. Se você importar de novo o mesmo arquivo sem alterações, o EntropIA pode ignorá-lo porque você já o adicionou. Se esse arquivo já estiver sendo importado na mesma coleção, ele espera a primeira operação: se ela ficar salva, a segunda não cria outro documento.

Durante a importação, o **Resumo da importação** informa qual arquivo está sendo processado, o progresso e quantos foram importados, ignorados ou apresentaram erro. Leia os nomes rejeitados ou a mensagem antes de tentar de novo.

**Verificação:** o documento precisa aparecer na coleção e abrir no visualizador. Um arquivo ignorado por ser duplicado não é um OCR que falhou: são etapas diferentes. Se parte da importação falhar, revise o resumo antes de repetir a seleção completa.

<a id="internet-archive"></a>
### 4.3. Importar do Internet Archive

Você pode trazer PDF e imagens públicos do [archive.org](https://archive.org) sem baixá-los à mão. Abra a caixa de diálogo em **Início → Importar → Do Internet Archive** ou, dentro de uma coleção, em **Importar → Importar do Internet Archive**. A caixa de diálogo ocupa quase toda a janela: à esquerda, os **Resultados**; à direita, o **Registro selecionado** com seus **Arquivos**.

1. Em **Descoberta**, escolha como encontrar o material:
   - **Busca:** preencha **Texto livre**, **Título**, **Autor** ou os anos **Do ano** / **Até o ano** e clique em **Buscar no arquivo**. **Resultados por página** muda quantos aparecem de cada vez; **Anterior** e **Próxima** percorrem as páginas.
   - **Coleção:** digite o **Identificador da coleção** do Internet Archive (por exemplo `opensource`) e, se quiser restringir o percurso, preencha os filtros opcionais **Texto livre** e **Do ano** / **Até o ano** antes de clicar em **Explorar**.
   - **Link:** cole um identificador ou um endereço `https://archive.org/details/…` e clique em **Abrir**.
2. Em **Tipo de arquivo**, marque o que buscar: **PDF** (qualquer PDF), **PDF + texto** (só os que o Internet Archive publica com camada de texto OCR) ou **Imagens** (JPEG, PNG e TIFF originais). É preciso pelo menos um. Os resultados e os registros são filtrados por esses tipos.
3. Escolha o que trazer:
   - **Arquivos avulsos:** toque em um resultado (ou em **Ver arquivos**) e marque os arquivos no painel direito. Cada um mostra o tamanho e se é o **original** ou um **derivado**. Os marcados como **restrito**, **criptografado** ou **privado** não podem ser importados.
   - **Registros inteiros:** a caixa de seleção de cada resultado seleciona todos os arquivos dele dos tipos escolhidos; **Selecionar todos os registros desta página** marca a página inteira.
   - **Busca inteira:** **Selecionar todos os N resultados** põe na fila todos os resultados, não só os da página. O Internet Archive entrega até 10.000 por busca; se houver mais, é avisado quantos entram. **Remover a fila** a desfaz.
   **Mostrar seleção** mostra o que foi escolhido; você pode remover um arquivo antes de continuar. Clique em **Continuar**.
4. Em **Destino**, escolha uma coleção ou **+ Nova coleção** e clique em **Preparar importação**.
5. Revise **Revise a preparação**: quantos arquivos serão importados, o tamanho deles e os **Duplicados**. Para um arquivo que já está nesta ou em outra coleção, escolha em **O que fazer** entre **Importar uma cópia independente** ou **Pular**. Se a sincronização estiver ativa com a opção **Tudo**, aparece o **Volume sincronizado estimado**: cada PDF ocupa cerca do dobro entre o original e suas páginas; uma imagem é sincronizada uma vez.
6. Clique em **Iniciar importação**. Cada arquivo é baixado, verificado e importado como qualquer PDF ou imagem. Ao terminar, **Importação concluída** detalha os importados, os ignorados e os com erro; **Abrir coleção** leva você à coleção.

**Importar em lotes.** Quando você pôs na fila uma busca inteira, o EntropIA a importa em lotes: prepara um (**Lote de N registros · X de Y já processados**), importa-o e continua com o próximo. Se você fechar o importador ou o aplicativo, a fila fica pausada; ao abrir de novo a caixa de diálogo, aparece **Importação em lotes pendente** com **Continuar a fila** ou **Descartar a fila**. Ao terminar, é indicado **A busca inteira foi importada**.

Só é feita uma importação do Internet Archive por vez. Se você fechar a caixa de diálogo ou o aplicativo enquanto uma importação comum está sendo baixada, ao abri-la de novo aparece **Importações em andamento → Retomar importação**. Assim como com os seus arquivos, a importação não executa OCR: se o PDF traz texto digital legível, ele é salvo como texto nativo; as páginas digitalizadas e as imagens precisam do **OCRL**, do **OCRH** ou de um lote. Revise os direitos de uso de cada obra antes de reutilizá-la.

<a id="paquetes-entropia-app"></a>
**Pacotes do EntropIA App.** O que você levanta com o aplicativo móvel chega como um arquivo `.entropia.zip`. Abra **Início → Importar → Importar pacote do EntropIA App** e clique em **Escolher pacote**. O EntropIA revisa o pacote completo antes de gravar qualquer coisa e mostra a sua **Impressão digital** (oito caracteres): compare-a com a que o aplicativo mostra. Se o pacote tiver um problema de conjunto, nada é importado; se o problema for de um único item, ele é rejeitado com o motivo e o resto é importado. Ao clicar em **Importar**, o lote se converte em uma coleção com o mesmo nome: as fotos e as páginas de cada documento ficam em ordem, com a versão editada como versão atual e o original intacto; as entrevistas trazem o áudio, as marcações e o consentimento. As entrevistas com consentimento pendente ou negado são puladas. No final, o **Resultado da importação** conta os importados, os pulados e os rejeitados, e dá o **Código de confirmação** para compará-lo com o aplicativo.

Importar de novo o mesmo pacote não duplica nada. Uma revisão nova de um documento atualiza o que já existe; se a revisão removeu páginas, elas não são apagadas: passam para um item à parte, **Páginas removidas — <título>**, na mesma coleção. Se o consentimento de uma entrevista não permitir guardar o áudio na nuvem, esse áudio não é sincronizado; se não permitir um serviço de transcrição, só é possível transcrevê-lo com um motor local.

### 4.4. Organizar fontes

![Relação entre coleção, documento, página/arquivo e texto.](images/03-organizacion-corpus.svg)

Uma organização simples pode ser:

- **Coleção:** `Entrevistas sobre vivienda`.
- **Documento:** uma entrevista, uma fotografia ou um relatório.
- **Página ou arquivo:** o áudio, a imagem ou uma folha específica de um PDF.
- **Texto:** texto reconhecido em uma página ou palavras transcritas de um áudio.

Use nomes de arquivo claros antes de importá-los: o título inicial do documento se baseia nesse nome. Não há uma opção para mover documentos entre coleções nem para ordenar as páginas deles manualmente.

### 4.5. Buscar dentro de uma coleção

Na coleção, **Pesquisar documentos...** consulta nomes, dados e conteúdo indexado, não só os cartões visíveis. Pode mostrar correspondências de escrita próximas identificadas como **Aproximado**. A lista carrega mais documentos conforme você rola. Para buscar em coleções diferentes, use a barra superior ou **Busca**; veja o [capítulo 7](#capitulo-7-buscar-informacion).

### 4.6. Exportar uma coleção

Abra **Exportar** ao lado do campo de busca de documentos. **Exportar para o EntropIA Web** envia a coleção diretamente para a sua conta.

A coleção oferece dois downloads:

- **Baixar o texto da coleção** junta em um único arquivo o texto extraído de todos os seus documentos, em ordem: **Texto (.txt)**, **Markdown (.md)**, **PDF (.pdf)**, **Word (.docx)** ou **CSV (.csv)**. As páginas com texto nativo do PDF são marcadas **(texto nativo do PDF)**; no CSV, cada linha traz **documento**, **arquivo**, **origem** (`ocr` ou `nativo`) e **texto**. Se nenhum documento tiver texto, isso é avisado e nada é baixado. Ao terminar, um aviso confirma o caminho exato onde o arquivo foi salvo (**Texto da coleção salvo em …**). Serve para ler, compartilhar ou levar o corpus a outra ferramenta de análise.
- **Baixar arquivo para o EntropIA Web** salva os dados da coleção, os textos e as análises. Você pode incluir imagens e PDFs, mas não áudios. Depois envie o arquivo em <https://hlab.com.ar/investigacion/importar-entropia>.

Nenhum dos dois serve para reconstruir a coleção no EntropIA. Para guardar tudo, incluindo os arquivos, use os [backups](#copias-de-seguridad).

### 4.7. Ler os indicadores de uma coleção

O cabeçalho resume documentos, tipos de arquivo e resultados como **OCR**, **STT**, **Embed**, **NER** e **Triplets**. Use-os para se orientar antes de processar; eles não substituem a revisão de cada página. A nuvem, o gráfico de palavras, as **Frases** e o grafo **Relações 3D** pertencem à **Análise de texto**, explicada no [capítulo 8](#capitulo-8-analizar-documentos-y-colecciones).

<a id="navegador"></a>
### 4.8. Navegar na web e salvar fontes

O **Navegador** abre páginas web dentro do EntropIA e salva o que você encontra como **fontes web** com a procedência: endereço original e final, data e hora da consulta (UTC) e impressão digital SHA-256. Abra-o com o botão **Navegador** da barra superior.

![Captura do Navegador: uma aba aberta, os botões Voltar, Avançar, Recarregar e de salvamento ao lado da barra Endereço, e a página web embaixo.](images/EntropIA-Navegador.webp)

1. Digite um endereço em **Endereço** e pressione Enter. Se o que você digitar não for um endereço, o Navegador o busca no mecanismo de busca escolhido (DuckDuckGo por padrão; também Brave, Google ou Startpage). Uma aba vazia mostra os seus **Sites salvos** como blocos com uma miniatura de cada página: o Navegador a captura sozinho na próxima vez que você visita esse site e a renova a cada visita (no macOS, os blocos mostram um ícone). Toque em um para abri-lo, use o lápis ou o xis que aparecem ao passar o cursor para editá-lo ou removê-lo, e **Adicionar site** para incluir outro. Abaixo dos blocos, **Mecanismo de busca** muda o buscador. **Voltar**, **Avançar** e **Recarregar** funcionam como em qualquer navegador. Você pode ter até 4 abas; o botão **+** abre uma nova e cada aba tem o seu botão para fechá-la.
2. Para salvar o que você está lendo, clique em **Capturar página** ou, com texto selecionado na página, em **Capturar seleção**. Aparece um rascunho com o texto, o endereço final e a impressão digital; revise-o e clique em **Salvar**, ou em **Descartar** se não quiser.
3. Um PDF que você baixa de uma página é verificado antes de ser oferecido: em **Downloads** ele aparece como **PDF verificado** e é salvo com **Salvar**. Se ele já estava entre as suas fontes, é indicado **Já está nas suas fontes** e outra cópia não é salva. Os arquivos que não são PDF vão para a **Pasta de downloads**, que você pode escolher com **Alterar**; o EntropIA não os abre.
4. **Fontes salvas** lista o que você salvou e permite buscar por título, endereço ou texto. A partir de uma fonte você pode **Abrir no navegador**, **Copiar endereço**, ver o PDF salvo, **Copiar para coleção**, **Copiar para o Zotero** ou **Excluir fonte**.

As fontes web não pertencem a nenhuma coleção. **Copiar para coleção** cria um documento novo e independente, e **Copiar para o Zotero** cria o item na biblioteca que você escolher; nos dois casos a fonte original não muda, e apagá-la não apaga as cópias. Se o Zotero não estiver aberto, a cópia fica na fila e é enviada sozinha quando ele responder. Se a página já estava nessa biblioteca, ela não é duplicada: é vinculada e, com uma [chave do Zotero](#capitulo-16-configuracion-y-herramientas-generales) com permissão de escrita, os campos que faltam são preenchidos, sem sobrescrever nenhum que já tenha dados.

No **modo normal**, o Navegador usa um perfil próprio. Se o site oferecer a opção **Lembrar de mim**, os cookies persistentes podem manter a sessão ao reiniciar o EntropIA. O site define quando a sessão expira. Isso não salva nem preenche sua senha.

Para navegar sem manter a sessão, selecione **Abrir aba anônima** e feche a aba ao terminar. Trocar de aba não a fecha. Os downloads e as fontes salvas permanecem disponíveis nos dois modos.

Nas versões do macOS anteriores à 14, apenas o modo anônimo está disponível.

Selecione **Configurações → Manutenção → Navegador → Limpar dados de navegação** e confirme para limpar os dados ao reiniciar o EntropIA. Será preciso entrar novamente nos sites. Suas coleções, fontes salvas e downloads não serão excluídos.

Alguns endereços e downloads são bloqueados por segurança; o motivo aparece abaixo da barra de endereço. O Navegador está disponível no Windows, no macOS e no Linux; se no seu sistema a página não for exibida, o aviso **Não foi possível abrir a página** indica o motivo.

---

<a id="capitulo-5-trabajar-con-documentos-y-assets"></a>
## Capítulo 5. Trabalhar com documentos, páginas e arquivos

![Captura de um documento: imagem original à esquerda, ferramentas do visualizador e painel de Notas à direita. Texto extraído muda a visualização central; Texto abre as ações de processamento.](images/EntropIA-Documento.webp)

### 5.1. Abrir e percorrer um documento

Ao abrir um cartão, a área principal mostra o visualizador e o painel de trabalho. Se um documento tiver várias páginas ou arquivos associados, selecione a página ou o arquivo de que você precisa no explorador e use **Página anterior**/**Próxima página** para navegar.

Cada aba tem seu próprio caminho, acima do conteúdo. A partir dele você pode usar **← Voltar**, voltar a **Coleções** ou à coleção atual e, com um documento aberto, **Documento anterior** e **Próximo documento**. Esses controles pertencem àquela aba.

### 5.2. Visualizador de PDF e imagens

Na aba **Documento**, use o primeiro botão da barra para posicioná-la no topo ou na lateral do visualizador. O EntropIA mantém a posição ao trocar de documento ou reiniciar o aplicativo. A barra ocupa no máximo duas linhas ou duas colunas. Para acessar as ferramentas ocultas, use a roda do mouse sobre a barra ou coloque o foco nela e use as setas do teclado.

As ferramentas disponíveis dependem do tipo de página ou arquivo:

- **Mover imagem (ferramenta mão):** deslocar a visualização.
- **Aumentar zoom** e **Diminuir zoom:** mudar o zoom do visualizador.
- **Ferramenta de anotação retangular** e **Ferramenta de anotação de sublinhado:** adicionar marcas à página.
- **Cor da anotação:** escolher a cor da marca.
- **Recortar para a seleção:** recortar a área selecionada.
- **Apagar região (preenchimento branco):** cobrir de branco a área escolhida.
- **Girar 90° à esquerda/direita** e **Rotação fina**: orientar a página com o giro desejado.
- **Pré-processar:** corrigir a inclinação da página e, com os modelos correspondentes, a orientação e a perspectiva.
- **Descurvar:** corrigir a curvatura do papel, por exemplo, perto da lombada de um livro. Requer o modelo UVDoc.
- **Duplicar página:** criar uma cópia da imagem ou do PDF antes de continuar uma edição.
- **Desfazer última edição** e **Refazer última edição:** percorrer as alterações recentes do visualizador.
- **Excluir anotação selecionada:** remover a anotação marcada.

As anotações são salvas com o documento. Use **Duplicar página** se quiser uma cópia separada antes de editar.

**Em PDFs**, você pode usar **Pré-processar** e **Descurvar** quando a página atual puder ser editada separadamente. Se você confirmar e a página mudar, o EntropIA salva uma nova versão no mesmo documento. O original é preservado. Use **Desfazer** para voltar à versão anterior.

Na nova versão, a página vira uma imagem e o texto nativo deixa de ser selecionável. As anotações e o OCR anterior são preservados, mas podem ficar desalinhados. Confira as marcas no visualizador e o texto reconhecido em **Texto**.

### 5.3. Reprodutor de áudio

Para ouvir um áudio, use **Reproduzir/Pausar**, a barra de posição, os saltos de **5 segundos** e o controle de volume. Na barra de posição, as setas voltam ou avançam 5 segundos; Home e End vão para os extremos. Se a reprodução falhar, distinga um formato incompatível de um arquivo movido ou excluído fora do EntropIA. Guarde o original antes de testar uma conversão.

### 5.4. Painel direito do documento

- **Notas:** tópicos e observações vinculadas ao documento ou à página.
- **Texto:** ações de OCR/STT, correção, resumo e campos editáveis de texto reconhecido ou transcrição.
- **Análise:** preparar o texto para buscas, reconhecer nomes e propor relações.
- **Mapa:** lugares associados ao documento.
- **Buscas:** encontrar palavras ou explorar materiais parecidos.
- **Layout:** estrutura detectada na página, como títulos, texto, tabelas e figuras; daqui também se [corrige uma caixa](#corregir-cajas) que o OCR cortou.
- **Metadados:** dados descritivos do arquivo, campos que você pode preencher, as [versões da imagem](#versiones-de-imagen) e o [histórico de processos](#historial-de-procesos) do documento.

Você pode ocultar o painel direito e voltar a exibi-lo com o controle lateral.

**Não confunda as duas entradas de texto:** **Texto extraído**, acima do visualizador, mostra o conteúdo digital; **Texto**, dentro do painel direito, reúne as ações para obtê-lo e trabalhar com ele. Se você vê a imagem mas não os botões de OCR, abra o painel direito e escolha **Texto**.

**Copiar**, **Baixar** e **Restaurar OCR original** ficam em **Texto extraído sobre o visualizador**, para imagens e PDF. O áudio mostra ali sua transcrição, mas não oferece esse menu de download.

### 5.5. Layout, metadados e histórico de processos

**Layout** mostra a estrutura de uma imagem ou página de PDF. A aba pode estar vazia se ainda não houver seções detectadas; a sobreposição fica desativada sem dados. Não há layout de áudio. Quando há resultados, você pode filtrar **Todos**, **Títulos**, **Texto**, **Tabelas**, **Figuras** ou **Notas**. Selecione uma seção para localizá-la na página e ver seus detalhes; no inspetor você pode copiar o texto, a localização ou os dados em formato JSON. Olhar o layout não modifica nem verifica a exatidão do OCR.

<a id="corregir-cajas"></a>
**Corrigir uma caixa que o OCR cortou ou não detectou.** Com **OCRH**, o GLM-OCR primeiro divide a página em caixas e depois lê cada uma. Às vezes uma caixa fica curta ou um parágrafo fica sem caixa, e esse texto falta em **Texto extraído**. Para recuperá-lo:

1. Em **Layout**, selecione o bloco afetado ou, se o texto não tiver caixa, o bloco que o precede na leitura.
2. No inspetor, em **Corrigir caixa**, escolha **Ajustar caixa** para mudar a caixa desse bloco, ou **Nova caixa depois desta** para desenhar uma caixa nova logo depois dele.
3. Sobre o documento, a caixa fica destacada com alças. Arraste uma borda ou um canto para esticá-la —por exemplo, a altura até caber o parágrafo inteiro— ou o interior para movê-la. Você pode ajustá-la várias vezes: nada é reconhecido ainda.
4. Clique em **Reconhecer texto da caixa**. **Cancelar** descarta a caixa sem mudar nada.

O EntropIA recorta a página nessa caixa e lê só esse recorte com o OCRL, no seu computador. O bloco mantém seu lugar na ordem de leitura, e uma caixa nova vai imediatamente depois do bloco escolhido. O texto reconhecido entra em **Texto extraído** nesse mesmo lugar: substitui o texto anterior do bloco e respeita as correções que você tiver feito à mão no restante. Se não encontrar o texto anterior (por exemplo, porque você reescreveu esse trecho), ele o coloca depois do bloco anterior; se também não conseguir localizá-lo, ele o adiciona ao final e avisa você para movê-lo.

Não requer chave nem tem custo. No Lite, se o pacote OCRL estiver faltando, ele pergunta antes de baixá-lo. O Pro lê a caixa com o **Motor OCRL** escolhido: o PP-OCRv5 Latin, a não ser que você tenha escolhido o do Lite e o pacote dele esteja baixado. Se o layout mudou enquanto você editava —por exemplo, porque terminou outro OCR do mesmo documento—, nada é salvo e é preciso tentar de novo. Como em uma edição manual, a busca se atualiza sozinha; as entidades e as triplas que já existiam não são refeitas até que você as peça.

Em **Metadados**, consulte os dados do arquivo. **Metadados personalizados** permite adicionar um campo, editar seu valor ou removê-lo. Não altera o arquivo original.

<a id="versiones-de-imagen"></a>
**Versões de uma imagem.** Cada edição do visualizador (recorte, apagamento, rotação) salva um arquivo novo e mantém os anteriores. Em **Metadados → Versões da imagem** você vê a lista: **Original**, **Versão 1**, **Versão 2**…, com uma miniatura, qual é a **Atual** e qual **Corresponde ao layout** ou **Corresponde ao texto**. **Usar esta versão** volta a mostrar a escolhida; nenhum arquivo é apagado. Se a imagem tiver anotações, o EntropIA avisa que elas podem não coincidir com a versão escolhida e pede confirmação. A mudança fica registrada no histórico de processos.

O EntropIA registra de qual arquivo saiu cada layout e cada texto, então avisa você quando eles não coincidem com a imagem que você está vendo:

- **Este layout pertence a outra versão da imagem** (com suas medidas): as caixas não são desenhadas sobre outra imagem. **Executar o layout novamente** o recalcula sobre a atual.
- **Este texto foi extraído de outra versão da imagem**, em **Texto extraído**: **Executar o OCR novamente** reconhece de novo a versão atual.
- Se o texto tiver correções feitas à mão, antes de executar o OCR novamente o EntropIA pergunta: **O texto tem correções manuais. Executar o OCR novamente vai substituí-las. Continuar?** Em um áudio, **Transcrever novamente** pede confirmação sempre que já existir qualquer transcrição (editada à mão ou não), para não sobrescrever nomes de falantes nem alterações, e guarda até 10 **Versões anteriores** localmente (não são sincronizadas). Os lotes nunca sobrescrevem um texto corrigido à mão.

Para revisar todo o arquivo de uma vez, use **Configurações → Manutenção → Revisar versões de imagem** ([16.6](#mantenimiento)).

<a id="historial-de-procesos"></a>
**Histórico de processos.** Abaixo dos metadados, **Histórico de processos** lista cada processo pelo qual o documento passou, do mais recente ao mais antigo, para que você possa rastrear e auditar o que foi feito com ele. Cada entrada mostra:

- o processo e a data;
- a **Ferramenta** que o executou e sua versão, quando conhecida (por exemplo, GLM-OCR com a versão da sua API);
- o **Modelo** e sua versão, se algum interveio;
- a versão do **EntropIA** que o executou;
- os **Parâmetros** (a região de um recorte, os graus de uma rotação, a página, a quantidade de páginas…);
- **Entrada** e **Saída**: a impressão digital SHA-256 do arquivo ou do texto antes e depois. Ela aparece abreviada; passe o cursor para vê-la completa. Duas impressões iguais indicam que o arquivo ou o texto não mudou.

São registrados a importação e a separação de um PDF em páginas; as edições do visualizador (recorte, apagamento, rotação, rotação fina, desfazer e refazer), a mudança de versão da imagem, o reparo de versão a partir de Manutenção e a duplicação; o OCR, com o motor de cada página (no Pro, também os motores locais); a correção de caixas; a edição manual do texto; o texto substituído por um [assistente externo](#asistentes-externos); a correção com LLM e a restauração do original; a transcrição e sua edição manual; e os embeddings, as entidades, as triplas e os resumos.

**Recarregar** volta a ler a lista e **Exportar JSON** salva o histórico completo, em ordem cronológica, no arquivo que você escolher, junto com os dados do documento.

> **Para ter em mente.** O histórico fica neste computador: não viaja com a [sincronização](#capitulo-15-sincronizacion-y-nube), então cada computador mostra os processos que ele mesmo executou. Ele começa na versão 1.4.0, de modo que os documentos anteriores só mostram o que foi feito com eles depois. A edição manual é agrupada por sessão: os salvamentos automáticos enquanto você digita contam como uma única entrada, que indica quantas vezes o texto foi salvo. Na correção, nos resumos, nas entidades e nas triplas aparece o modelo configurado em **Parâmetros do modelo** no momento de salvar o resultado (no Pro, o modelo local quando você o usou). Excluir um documento exclui também seu histórico.

### 5.6. Excluir um documento ou uma página

A lixeira de um cartão exclui o documento inteiro e seus arquivos e dados associados. O controle **Excluir a página ativa**, ao lado do caminho dessa aba, exclui só a página ou o arquivo selecionado. A exclusão também o remove das outras abas que o tinham aberto.

> **Atenção:** antes de excluir, confira o nome e a confirmação. Se a página ou o arquivo estiver citado em Escrita, o EntropIA avisa: a citação mantém o trecho salvo, mas deixa de poder abrir a fonte original. A exclusão não substitui uma cópia externa do arquivo.

---

<a id="capitulo-6-obtener-texto-de-documentos"></a>
## Capítulo 6. Obter texto de documentos

O texto permite buscar e analisar o que aparece em uma página ou é dito em um áudio. **A importação não inicia automaticamente o OCR nem a transcrição** (só salva o texto nativo dos PDFs digitais). Abra o documento e escolha **Texto**.

### 6.1. OCR de PDF ou imagem

1. Selecione um PDF ou uma imagem compatível.
2. Abra **Texto** e clique em **OCRL** ou **OCRH**.
3. Espere a solicitação terminar.
4. Leia o resultado e compare-o com a página original.
5. Corrija à mão os erros relevantes, se necessário.

| Botão | No Lite | No Pro |
|---|---|---|
| **OCRL** (*Extrair texto*) | OCR local rápido: o PP-DocLayoutV4 detecta o layout da página e o PP-OCRv6 Tiny lê o texto, em ordem de leitura. Sem chave nem custo. Na primeira vez pergunta antes de baixar o seu pacote (67 MiB, uma única vez); depois funciona sem conexão. | OCR local rápido: o PP-DocLayoutV3 detecta o layout e o PP-OCRv5 Latin lê o texto. Vem com a base de IA do Pro: sem outro download, chave nem custo, e sem conexão. Em **Configurações → Motores → Motor OCRL** você também pode escolher o motor do Lite, mais rápido, que é baixado uma única vez. |
| **OCRH** (*OCR de alta precisão*) | GLM-OCR pela internet; requer a chave em **Configurações → APIs remotas**. As tabelas aparecem como tabelas. | Conforme o **Modo OCRH** (**Configurações → Motores**): **Local** (**GLM-OCR local** ou **PaddleOCR-VL 1.6 GGUF** em GPU —NVIDIA, AMD, Intel ou Apple com ≥4 GB de VRAM—, ou **PaddleOCR-VL** em CPU), **GLM-OCR (z.ai)** remoto ou **Automático** (tenta o GLM-OCR remoto e, se falhar ou responder vazio, o local). |

**Todas as páginas.** Em um documento de várias páginas (como um PDF), a aba **Texto** oferece **Todas as páginas** junto a **OCRL** / **OCRH** para processar de uma vez todas as páginas que ainda não têm texto. Ela pula automaticamente as páginas já reconhecidas, as editadas à mão e as que já estão na fila, e ao terminar mostra um aviso com o resumo do resultado.

**Texto nativo e OCR.** Os PDFs digitais já trazem seu texto, que é salvo na importação. Clicar em OCRH (ou OCRL) sempre passa a página pelo motor escolhido e substitui esse texto nativo pelo reconhecido; isso é útil quando o texto digital está quebrado —por exemplo, letras sem sentido porque as fontes do PDF não trazem sua tabela de caracteres—. Se a página já tinha correções feitas à mão, o EntropIA pede confirmação antes de substituí-las.

Embora seja possível importar arquivos WebP/TIFF/TIF, o GLM-OCR não aceita esses formatos de imagem. Converta uma cópia para PNG/JPG antes de reconhecê-la com o GLM-OCR. Mudar só a extensão do arquivo não converte seu conteúdo.

### 6.2. Corrigir ou resumir o texto

| Ação visível | Para que serve | Requisito |
|---|---|---|
| **OCRC** | Substituir o texto extraído por uma correção automática. Não pede aceitação prévia. Revise o resultado. Ao passar o cursor sobre o botão, a dica indica qual motor vai ser executado. | Texto disponível e OpenRouter configurado. No Pro, com o **Modo LLM** em **Local** ou **Automático**, o **Corretor local (Qwen3-VL)** é preferido automaticamente quando está instalado e há GPU com ≥6 GB de VRAM (mesmo que você tenha chave do OpenRouter); se nenhum estiver disponível, o botão diz **Configure o OpenRouter ou instale o corretor local**. |
| **OCRR** ou **Resumo** | Gerar uma síntese do texto disponível. | OpenRouter configurado; no Pro, também o modelo local conforme o **Modo LLM**. |
| **Restaurar OCR original** | Voltar ao texto OCR original disponível depois de uma correção. | Que exista um original recuperável. |

A correção e o resumo podem omitir dados ou mudar o sentido. Se a coleção tiver um [Contexto para a IA](#contexto-ia), a correção o lê para respeitar grafias e nomes. **O OCRC aplica o resultado ao terminar**; o resumo é mostrado separadamente. As páginas longas são corrigidas por partes, para que o modelo não corte nem repita o texto. Compare nomes, números e citações com o documento. Para reverter o OCRC, abra **Texto extraído** sobre o visualizador e use **Restaurar OCR original**. Se você editou o texto à mão depois de corrigi-lo, preserve primeiro o que quiser manter.

### 6.3. Transcrever áudio

1. Abra o áudio e confira se ele pode ser reproduzido.
2. No painel **Texto**, escolha **STT** para converter a voz em texto.
3. Espere a transcrição e revise o texto junto com o áudio.
4. Corrija erros de nomes, turnos de fala ou palavras duvidosas.
5. Se estiver disponível, peça um **Resumo** do texto transcrito.

**No Lite**, a transcrição usa o AssemblyAI e requer internet e uma chave de acesso; o áudio necessário para a tarefa é enviado a esse serviço. Em **Configurações → APIs remotas → AssemblyAI**, **Identificação de falantes no áudio da coleção** ativa ou desativa a separação de intervenções.

**No Pro**, o **Modo STT** decide: **Local** (o áudio não sai do computador), **AssemblyAI** ou **Automático** (local primeiro, AssemblyAI se necessário). Com o modo local, o **Motor STT local** pode ser **Parakeet (rápido)** —Parakeet TDT, 25 idiomas, baixa o modelo uma vez, cerca de 2,5 GB— ou **Whisper** (faster-whisper, para idiomas que o Parakeet não cobre). **Detectar falantes** marca cada trecho com **Hablante A**, **Hablante B**… (até 4, só com Parakeet; baixa um modelo de diarização de cerca de 400 MB).

**Renomear falantes.** Quando a transcrição tem marcações de falantes (do AssemblyAI ou do motor local), **Renomear falantes** no painel **Texto** permite substituir «Hablante A» pelo nome da pessoa em todo o texto; **Aplicar nomes** salva a alteração e **Ocultar** fecha o formulário. Revise as atribuições ouvindo o áudio: identificar turnos não confirma a identidade de uma pessoa.

**Transcrever de novo.** Sempre que o áudio já tiver uma transcrição —editada à mão ou não—, **Transcrever novamente** pede confirmação antes de substituí-la, para não sobrescrever nomes de falantes nem alterações. A transcrição substituída não se perde: ela fica, com seus nomes de falantes, em **Versões anteriores**, abaixo da transcrição. Ali cada versão mostra quando foi substituída, com qual motor foi feita e sua primeira linha; **Restaurar** a coloca de volta como transcrição atual, e a que estava passa para a lista. São guardadas localmente as 10 mais recentes de cada áudio: quando entra a décima primeira, a mais antiga é descartada. As versões anteriores são guardadas só neste computador: não viajam com a sincronização.

O ditado por microfone usa o mesmo motor (AssemblyAI no Lite; o do **Modo STT** no Pro) e não usa a identificação de falantes. **Resumir a transcrição é outra tarefa e requer o OpenRouter** (ou, no Pro, o modelo local), além de dispor do texto.

### 6.4. Conferir, copiar e baixar

1. Selecione a página ou o áudio e abra **Texto** no painel direito.
2. Expanda **Texto extraído** ou **Transcrição** para editar. As alterações são salvas quando você para de digitar; elas também podem atualizar a preparação para buscas e embeddings, que no Lite usa o OpenRouter (no Pro, o motor de embeddings escolhido).
3. Para ler o resultado com formatação, escolha **Texto extraído** sobre o visualizador esquerdo.
4. Em **imagens e PDF com texto de OCR**, use ali **Copiar** ou **Baixar → Markdown / PDF / Word (.docx)**. Ao salvar, um aviso confirma o caminho exato (**Salvo em …**).

**Áudio:** essa visualização permite ler a transcrição, mas não tem o menu de download anterior. Para mantê-la fora do EntropIA, selecione e copie manualmente o texto do campo editável para um arquivo seu. Guarde também o áudio original.

Se houver blocos de layout disponíveis, consulte-os em **Layout**. Não é uma verificação de exatidão: revise a imagem original.

![Fluxo: fonte, texto, revisão e busca.](images/04-texto-y-busqueda.svg)

### 6.5. Se o texto não aparecer

- Confira se você abriu a página ou o áudio corretos e se a tarefa terminou.
- Revise a mensagem do serviço em **Texto**.
- Para buscar conteúdo, confira se é preciso usar **Análise → INDEX**.
- Se o serviço não responder, revise a chave e a conexão em **Configurações → APIs remotas**. No Pro, revise também o modo escolhido em **Motores**, os downloads em **Modelos locais** e o ambiente em **Dependências de IA**.
- Se o aviso disser que o texto **foi extraído de outra versão da imagem**, clique em **Executar o OCR novamente** ([5.5](#versiones-de-imagen)).
- Se uma foto estiver escura, inclinada ou borrada, guarde o original e tente com uma cópia mais clara e reta.
- Se faltar só um parágrafo ou o final de um bloco, não repita o OCR da página: [corrija essa caixa](#corregir-cajas) em **Layout**.

---

<a id="capitulo-7-buscar-informacion"></a>
## Capítulo 7. Buscar informação

O EntropIA tem várias buscas. Escolha a adequada; nem todas buscam a mesma coisa.

| Onde | O que busca | Quando usar |
|---|---|---|
| **Buscar coleções...** | Nomes de coleções. | Encontrar um espaço de trabalho. |
| **Pesquisar documentos...** | Nomes, dados e conteúdo indexado da coleção aberta; pode incluir variantes aproximadas. | Localizar fontes dentro de uma coleção. |
| **Busca superior** | Até 20 documentos por nome, metadados ou texto indexado do conjunto de coleções e, em um grupo à parte, até 5 obras da Biblioteca. | Encontrar um ou vários termos e abrir um documento ou obra. |
| **Buscas → Buscar por texto semelhante (FTS)** | Até 10 documentos de coleções diferentes, por meio de termos e possíveis variantes de escrita. | Buscar conteúdo léxico, não fazer uma pergunta ao modelo. |
| **Páginas semelhantes** | Até 5 páginas ou arquivos relacionados ao selecionado, com porcentagem de semelhança e pré-visualização. | Explorar fontes por conteúdo parecido. |
| **Biblioteca → Buscar obras** e **Escrita → Obras** | Obras do Zotero sincronizadas por título, autor ou significado; Obras também mostra passagens com sua página. | Encontrar a bibliografia própria e citar uma página específica ([cap. 12](#biblioteca)). |
| **Chat de investigação** | Responde perguntas sobre o texto reconhecido nos seus documentos, na Biblioteca ou em ambos, e pode mostrar as fontes. | Pedir uma explicação que você possa conferir nas fontes. |
| **Investigar** | Desenvolve uma pergunta de pesquisa a partir de coleções selecionadas, da Biblioteca ou de ambas, e prepara um relatório com fontes. | Explorar uma pergunta ampla passo a passo. |

### 7.1. Buscar uma palavra ou vários termos

1. Digite um termo na busca superior ou em **Buscas**.
2. Revise os títulos. Em **Buscas** do documento, a coleção é conferida ao abrir o resultado; ela nem sempre aparece na lista.
3. Abra o resultado e confira o trecho no documento original.
4. Se um OCR produziu uma variante, tente também outras grafias ou uma parte distintiva da frase.

A busca léxica compara termos do título, dos dados ou do texto indexado e pode incluir variantes ortográficas próximas. Se não encontrar todos os termos juntos, ela pode ampliar para correspondências parciais. **Não equivale a buscar sinônimos nem a interpretar uma pergunta.** As aspas não garantem uma frase literal e não há operadores booleanos avançados. Para buscar conteúdo, primeiro obtenha o texto e, se ele não aparecer, clique em **Análise → INDEX**.

Em **Buscas → Buscar por texto semelhante (FTS)** podem aparecer até 10 documentos; essa lista é diferente dos resultados da busca superior. Cada resultado mostra seu título, sua coleção e um trecho do texto com as palavras encontradas destacadas. Se o documento corresponder só pelo título ou pelos dados, nenhum trecho é mostrado. Um resultado aproximado indica com qual variante foi encontrado.

### 7.2. Buscar materiais parecidos

Para encontrar páginas ou arquivos parecidos, selecione um com texto e clique em **EMBED** em **Análise**. Depois abra **Buscas** e revise a seção **Páginas semelhantes**, que é carregada ao entrar: não é um botão adicional. A ferramenta compara o conteúdo com outros materiais preparados. No Lite, gerar embeddings requer internet e o OpenRouter; no Pro eles podem ser calculados no computador com o BGE-M3 local. Os dois produzem vetores compatíveis do mesmo modelo.

Prepare também os outros materiais que você quer comparar. Se só uma página tiver embeddings, isso não basta para encontrar outras semelhantes. Para processar várias coleções, use [Lotes](#capitulo-14-procesamiento-por-lotes).

A pré-visualização permite ler o trecho e, quando disponível, voltar ao documento de origem. A semelhança serve como pista para revisar; não demonstra que duas fontes digam a mesma coisa.

### 7.3. Chegar do resultado à fonte

Ao abrir um resultado, confira o título, a coleção e a página ou o arquivo. Use o caminho de navegação para voltar. Se precisar de uma lista de citações e fontes, consulte [Chat de investigação](#capitulo-13-chat-y-agentes-de-entropia) ou [Investigar](#capitulo-10-investigacion).

> **Importante:** FTS é uma busca léxica que pode incluir variantes de escrita; **Páginas semelhantes** compara representações do conteúdo. Nenhuma das duas demonstra por si só que uma fonte sustente uma afirmação.

Para saber como cada buscador ordena e compara, consulte o [Anexo A. Algoritmos de busca](#anexo-a-algoritmos-de-busqueda).

---

<a id="capitulo-8-analizar-documentos-y-colecciones"></a>
## Capítulo 8. Analisar documentos e coleções

### 8.1. Ações de análise por documento

Abra **Análise** no painel do documento. Os indicadores mostram se uma ação está pendente, em andamento, concluída ou com erro.

| Ação | O que faz | Quando usar e resultado |
|---|---|---|
| **INDEX** | Prepara o texto reconhecido para que você possa encontrar suas palavras. | Use se você não encontra palavras que aparecem no texto. Compara palavras, não busca sinônimos. |
| **EMBED** | Prepara uma página ou arquivo com texto para compará-lo com materiais parecidos. | Use antes de **Páginas semelhantes**. No Lite requer o OpenRouter e conexão com a internet; no Pro pode usar o BGE-M3 local. |
| **NER** | Propõe nomes de pessoas, lugares, instituições e datas. | Revise os resultados em **Entidades**; no Lite usa um serviço pela internet, no Pro pode usar o spaCy local. |
| **TRIPLET** | Propõe relações entre elementos; por exemplo, quem fez o quê, com a frase de onde isso sai. | Revise cada relação e corrija suas partes se necessário. No Lite requer o OpenRouter; no Pro, também o modelo local. |

**INDEX** prepara o documento; **EMBED** trabalha com a página ou o arquivo selecionado. **NER** e os resumos usam a página selecionada, ou o documento quando não há seleção. Primeiro obtenha e revise o texto. Um indicador inativo não significa necessariamente que não existam resultados salvos: revise também as listas antes de repetir uma tarefa.

### 8.2. Entidades, relações e mapa

Em **Entidades** você pode criar, editar ou excluir pessoas, organizações, lugares, datas e outros elementos. Ao editar uma entidade, você também pode mudar o tipo dela (por exemplo, de **DATE** para **MISC**) com o seletor ao lado do texto. As propostas de baixa confiança podem não aparecer na lista. Em **Triplas semânticas**, preencha **sujeito**, **predicado** e **objeto**; nenhum campo pode ficar vazio. Salve com o controle de confirmação ou Enter e cancele a edição com X ou Esc. Para apagar uma tripla, o controle pede confirmação com um segundo clique. Revise cada relação contra a fonte.

**A frase de cada relação.** Ao extrair triplas, o modelo também devolve a frase de onde sai cada uma, e o EntropIA a salva. Ao abrir uma relação —a partir do documento ou de [Relações 3D](#relaciones-3d)— o visualizador destaca essa frase no texto e marca suas partes: **Sujeito**, **Relação** e **Objeto**. Com várias ocorrências, **Ocorrência 1 de 3** e os botões **Anterior** / **Próxima** as percorrem. A legenda explica o que foi encontrado:

- **Literal no texto:** as palavras estão na frase.
- **Inferido (sublinhado pontilhado):** o modelo reconstruiu essa parte a partir da frase.
- **Em outro ponto do documento (também destacado):** a palavra aparece em outro lugar do texto.
- **Inferido pelo modelo a partir do contexto, sem palavras para isso no documento:** não há nada para destacar; trate-o com mais cuidado.
- **Referência aproximada:** só foi encontrada uma entidade, não a relação; as triplas antigas ou feitas à mão não têm frase salva.

<a id="alias-de-entidades"></a>
**Aliases de entidades.** Um mesmo nome costuma aparecer escrito de várias maneiras («C. Cuevas», «Carmela Cuevas», «Sra. Cuevas»). Para uni-las sem reescrever o texto:

1. Em **Entidades**, ao lado de uma menção, clique em **Igual a…**.
2. Em **Nome canônico**, digite a forma correta ou escolha uma de **Outras menções neste documento**. A **Menção original (alias)** fica como está.
3. Clique em **Salvar**.

A partir desse momento, as entidades do documento e as Relações 3D leem o alias como o nome canônico em todo o arquivo, sem modificar nenhuma menção. Um alias não pode apontar para outro alias: escolha diretamente o nome final. **Laboratório → Aliases** lista todos os aliases para **Editar** ou **Excluir** (as menções não mudam) e oferece **Sugestões**: grupos de nomes que parecem a mesma entidade. Antes de clicar em **Aceitar**, você pode escolher qual nome do grupo fica como nome canônico. Nada é unido sozinho: cada grupo é aceito com **Aceitar** ou descartado com **Descartar**. Os aliases viajam com a sincronização se você escolheu **Tudo**.

**Histórico de alterações.** Depois de corrigir o OCR, editar o texto ou reprocessar um documento, abra **Laboratório → Aliases**. O histórico fica apenas neste dispositivo, mesmo que você sincronize os aliases. Cada extração de entidades ou triplas pode aparecer como **Pendente**, **Concluída** ou **Substituída** por uma alteração posterior.

Os aliases salvos são mantidos. **Ativo** indica que a variante tem menções; **Sem menções**, que ela não aparece mais. **A revisar** indica menções desatualizadas e **Conflito de tipos**, tipos de entidade incompatíveis. Os resultados anteriores ao histórico são mantidos sem verificação até que o texto mude. Entre as relações antigas, não é possível distinguir as que você adicionou manualmente.

No Pro, o spaCy pode atualizar as entidades automaticamente neste dispositivo. O Lite não envia texto automaticamente para essas atualizações. Em ambas as versões, selecione **Revisar envio** e confira a página ou o documento, a extração, o provedor e o modelo. **Confirmar envio** autoriza apenas esse envio externo. Se ele falhar, o aplicativo não troca automaticamente de provedor ou modelo.

Em **Laboratório → Aliases**, use **Tipo de entidade dos aliases** para filtrar os aliases salvos sem alterar as sugestões. Tanto a variante quanto o nome canônico contam. Um alias pode aparecer em vários tipos. **Outros / sem tipo** reúne os aliases sem correspondência com as oito categorias do arquivo.

**Sugestões** é uma única lista com os grupos de todos os tipos de entidade, e cada grupo indica o seu. Em **Tipo de entidade das sugestões**, deixe **Todos os tipos** (a opção inicial, que pode demorar mais para carregar) ou escolha um dos oito: **Pessoas**, **Lugares**, **Organizações**, **Datas**, **Anos**, **Meses**, **Dias** ou **Horas**. Este filtro é independente: não altera o dos aliases salvos nem a categoria de referência escolhida acima em **Tipo de entidade**. As ações dependem do tipo do grupo: em **Pessoas** você pode remover nomes ou adicionar variantes; nos outros tipos, pode **Unir** ou **Descartar** cada nome separadamente.

O alias se aplica à **variante**, não ao **nome canônico**. Não é possível unir uma variante que também aparece em outro tipo de entidade, pois isso mudaria a leitura dessas outras menções. Um nome canônico já usado para uma organização e um lugar pode receber variantes exclusivas da organização. Ao escolher outro nome canônico, o aplicativo verifica as variantes novamente.

**Revisar uma possível sigla.** Em **Organizações**, uma linha marcada **Possível sigla** dentro de **Sugestões** propõe que uma sigla e um nome completo são a mesma organização, por exemplo **CGT** e **Confederación General del Trabajo**. Ela só aparece se as iniciais coincidem e, além disso, os dois nomes compartilham documentos ou entidades relacionadas.

1. No campo de busca de **Sugestões**, digite a sigla ou o nome completo: com qualquer um dos dois você encontra a linha.
2. Revise os dados: iniciais coincidentes, documentos compartilhados, entidades relacionadas em comum, períodos e outros significados possíveis. A pontuação é um guia, não uma probabilidade.
3. Confira nos documentos se é a mesma organização. Uma mesma sigla pode nomear várias.
4. Clique em **Revisar união** para abrir o mesmo diálogo de **Unir grupos**, explicado abaixo, ou em **Descartar correspondência** se não for o caso.

Nada é unido automaticamente: só é salvo quando você confirma nesse diálogo. **Sem períodos para comparar** é um dado neutro: não aumenta nem diminui a pontuação.

**Unir grupos que nomeiam a mesma entidade.** Uma sigla e seu nome completo podem ficar em grupos separados. Por exemplo, para reunir **CGT** e **Confederación General del Trabajo**:

1. Em **Sugestões**, abra o grupo da organização e clique em **Unir grupos**.
2. Em **Buscar grupos**, digite `Confederación General del Trabajo`. A busca percorre todas as páginas e só oferece grupos do mesmo tipo de entidade. Clique em **Adicionar** em cada grupo que corresponda.
3. Escolha um único **Nome canônico**, por exemplo **Confederación General del Trabajo**.
4. Revise as duas listas: **Variantes que serão unidas** e **Pendentes: não são unidas**. As pendentes são mostradas para que você as veja, mas não são unidas automaticamente.
5. Clique em **Unir variantes**. Até então nada é salvo; **Cancelar** fecha sem alterações.

> **Não una uma regional à central por acidente.** Buscar `CGT` também pode mostrar **CGT Regional Mar del Plata**, que é outra organização: não a adicione ou, se ela já estiver entre os **Grupos selecionados**, clique em **Remover**. Leia o nome completo de cada grupo antes de confirmar e, se tiver dúvida sobre qual organização uma sigla nomeia, confira nos documentos. As diferentes grafias da regional são unidas à parte, com seu próprio nome canônico.

Uma variante fica pendente, por exemplo, se você já descartou essa correspondência, se ela corresponde a outro nome de referência ou, em **Lugares**, se nomeia outro lugar ou vários lugares têm o mesmo nome. Se nenhuma variante que possa ser unida conectar dois grupos diferentes, não há nada para confirmar. Se o arquivo mudou desde a pré-visualização, nada é salvo e você precisa revisar a seleção novamente. Para desfazer uma união, exclua seus aliases em **Aliases de entidades**.

A aba **Mapa** mostra lugares associados ao documento. Você pode selecionar um marcador, ajustar a localização e salvá-la, ou restaurá-la quando disponível. Ver o mapa e buscar lugares requer internet. Confira se cada lugar corresponde à fonte.

### 8.3. Análise de texto de uma coleção

Dentro de uma coleção, abra o painel lateral com **Mostrar análise de texto**. Esse painel conta palavras de textos reconhecidos e de transcrições salvas e desenha as relações já extraídas; não gera resumos nem interpreta os documentos.

![Detalhe da análise de texto de uma coleção: nuvem de palavras, gráfico de frequências e abas Visualização e Configurações.](images/EntropIA-Analisis-detalle.webp)

- **Visualização:** nuvem **As N palavras principais** e gráfico **As 20 palavras principais**. Cada gráfico pode ser baixado como PNG.
- **Frases:** frases frequentes, palavras associadas e árvore de palavras; explicado em [8.5](#frases).
- **Relações 3D:** grafo das relações da coleção; explicado em [8.4](#relaciones-3d).
- **Configurações:** em **Visualização de texto**, escolher entre 20 e 100 termos para a nuvem (50 inicialmente) e adicionar **Stopwords personalizadas** separadas por espaços, vírgulas ou ponto e vírgula; em **Relações 3D**, ajustar o que o grafo mostra e como ele é desenhado ([8.4](#relaciones-3d)). Essas preferências são mantidas por coleção neste computador.
- **Ocultar análise de texto:** fechar o painel.

Se ainda não houver texto reconhecido ou transcrições, a coleção não tem palavras para contar. Primeiro revise o texto dos seus documentos. A contagem usa os textos salvos neste computador e não requer uma chave de IA.

**Leitura recomendada:** uma palavra grande aparece muitas vezes; não é necessariamente a ideia mais importante. Revise **Configurações** para excluir termos de preenchimento e compare os resultados com documentos concretos. Os erros de OCR também contam como palavras.

<a id="relaciones-3d"></a>
### 8.4. Relações 3D de uma coleção

A aba **Relações 3D** do painel de análise desenha, em três dimensões, as triplas da coleção: cada nome (sujeito ou objeto) é um ponto e cada relação, uma linha com seu vínculo. Um mesmo nome escrito com outras maiúsculas ou espaços conta como um único ponto, e os [aliases](#alias-de-entidades) são desenhados com seu nome canônico.

1. Primeiro extraia relações: **TRIPLET** em cada documento ou **Triplas** em [um lote](#capitulo-14-procesamiento-por-lotes). Sem triplas, a aba indica **Ainda não há relações**.
2. Abra a coleção, clique em **Mostrar análise de texto** e escolha **Relações 3D**. No alto aparece um resumo de quantos nomes e relações existem. A rede começa enquadrada por inteiro e se ajusta ao painel; **Ampliar o painel para a largura total** lhe dá a janela inteira e **Voltar à meia largura** a devolve.
3. Arraste para girar o grafo e use a roda do mouse para aproximar. Passe o cursor sobre um ponto ou uma linha para lê-lo. Uma relação que o texto repete mostra quantas vezes (**×3**).
4. Clique em um ponto para abrir seu detalhe: o nome e seus vínculos são destacados, e **Relações** lista suas triplas, separadas em **No grafo** e **Não desenhadas no grafo** (as que ficaram de fora por um máximo ou um filtro de **Configurações**; podem ser abertas mesmo assim). **Adicionar todas as suas relações ao grafo** soma as ocultas desse nome e **Voltar ao grafo filtrado** as retira.
5. Para ir ao texto: **Ver onde aparece no texto** (em um nome), **Ver esta relação no texto** (em uma linha) ou **Abrir a passagem com esta relação destacada** (em uma tripla da lista). O documento se abre com a frase destacada ([8.2](#capitulo-8-analizar-documentos-y-colecciones)) e, com **← Voltar**, você retorna ao grafo onde o deixou. **Fechar os detalhes** volta à rede completa.
6. **Salvar o grafo para o Gephi (.gexf)** baixa a rede visível como arquivo GEXF, para analisá-la no [Gephi](https://gephi.org) ou em outra ferramenta de redes.

**Ajustar a rede.** Em **Configurações → Relações 3D** (as alterações só afetam o que se vê; as entidades e relações salvas não mudam; **Restaurar padrões** volta ao início):

| Grupo | Ajustes |
|---|---|
| **O que é mostrado** | **Máximo de entidades visíveis**, **Máximo de relações visíveis**, **Mínimo de conexões por entidade**, **Mínimo de aparições como sujeito** e **como objeto**, **Mínimo de repetições por relação**, **Incluir nós isolados**. Cada entidade que entra o faz com todas as suas relações; se for preciso cortar, entram primeiro as mais conectadas. |
| **Aparência** | **Tamanho dos nós**, **Opacidade das relações**, **Mostrar setas**, **Mostrar o vínculo ao passar o cursor**. |
| **Exploração** | **Distância entre nós conectados**, **Força de repulsão**, **Tempo de estabilização (segundos)**, **Rotação automática** e **Algoritmo de disposição**: **Forças** (a disposição geral), **Comunidades** (as entidades muito conectadas se separam e seus vizinhos se agrupam ao redor) ou **Hierarquia radial** (anéis que vão dos sujeitos que iniciam relações até os objetos que as recebem). |

Quando um ajuste oculta nomes, o grafo avisa (por exemplo, **12 nomes estão ocultos pelos limiares mínimos**). O grafo usa as triplas salvas neste computador e não requer uma chave para ser desenhado. As relações são propostas do modelo: corrija-as em **Análise → Triplas semânticas** de cada documento e abra a aba de novo.

<a id="frases"></a>
### 8.5. Frases e palavras associadas

A aba **Frases** da análise de texto trabalha sobre o mesmo texto que a nuvem de palavras, neste computador e sem chaves:

- **Frases frequentes:** as sequências de palavras que mais se repetem na coleção. **Palavras por frase** escolhe seu comprimento, de 2 a 5. Se nada se repetir com esse comprimento, isso é indicado.
- **Uma palavra em contexto:** digite uma **Palavra** (por exemplo `guerra`).
  - **Palavras associadas** lista as que aparecem perto dela mais do que o esperado por acaso, com quantas vezes aparecem perto e sua pontuação **G²** (log-verossimilhança): quanto mais alta, mais forte a associação.
  - **Árvore de palavras** mostra o que vem **Depois** ou **Antes** dessa palavra, ramificado por frequência: serve para ver seus usos e fórmulas habituais.

As **Stopwords personalizadas** de **Configurações** também são excluídas aqui. Como na nuvem, os erros de OCR contam como palavras e uma associação forte é uma pista para ler as fontes, não uma conclusão.

---

<a id="capitulo-9-notas-y-topicos"></a>
## Capítulo 9. Notas e tópicos

### 9.1. Classificar com tópicos

Em **Notas**, use **Tópicos** para atribuir palavras-chave ao documento, como `censo`, `trabajo` ou `vida cotidiana`. Digite um tópico e confirme-o com Enter ou vírgula. Você pode escolher sugestões existentes e remover um tópico com o controle correspondente.

### 9.2. Criar e editar notas

![Detalhe de Notas em um documento: campo de tópicos, editor com formatação e ditado, botão para salvar e lista de notas.](images/EntropIA-Notas-detalle.webp)

1. Abra a página ou o arquivo a que sua observação se refere.
2. Em **Notas**, procure o editor sob o título **Adicionar nota**; ele já está aberto, não é preciso clicar nesse título.
3. Escreva em **Escreva uma nota...** e use o editor para aplicar negrito, itálico, títulos, listas, citações ou links.
4. Clique em **Salvar nota**.
5. Para ler uma nota anterior, abra-a na lista. **Editar nota** permite alterá-la; **Excluir nota** pede confirmação.

A nota nova fica associada à página ou ao arquivo ativo; só sem seleção ela fica no documento. Os tópicos classificam o documento. Ao mudar de página, revise suas notas. Para ditar, clique em **Iniciar ditado**; você precisa de permissão de microfone e, no Lite, do AssemblyAI configurado (no Pro, o motor do **Modo STT**). As notas exigem **Salvar nota**, ao contrário do salvamento automático do manuscrito.

### 9.3. Reutilizar notas ao escrever

Em **Escrita → Notas**, busque uma nota, abra-a e revise sua origem. **Inserir como texto** copia o conteúdo como texto independente. **Inserir como link** adiciona um link para voltar a consultá-la. O painel busca notas de todos os seus documentos; não permite limitar a busca às coleções de um manuscrito.

Se a nota vinculada mudar ou desaparecer, a Escrita mostra seu estado e mantém o texto do manuscrito. Se a nota não existir mais, o link não consegue abri-la.

Você também pode selecionar uma frase do manuscrito e usar **Salvar a seleção como nota**; depois escolhe o documento ao qual ela corresponde. Essa ação cria uma nota, não uma citação bibliográfica.

---

<a id="capitulo-10-investigacion"></a>
## Capítulo 10. Investigação

**Investigar** permite formular uma pergunta, escolher onde buscar —suas coleções, sua Biblioteca do Zotero ou ambas— e obter um relatório acompanhado de fontes. É diferente de uma busca por palavra e do chat breve do capítulo 13.

![Percurso geral das fontes e notas até a escrita.](images/05-investigar-y-escribir.svg)

### 10.1. Criar uma investigação

![Captura de Investigar: investigações anteriores à esquerda e formulário Nova investigação com Modelo, Buscar em e Escopo de coleções à direita.](images/EntropIA-Agente.webp)

1. Na barra superior, abra **Agente de investigação**; a página se chama **Investigar**.
2. Em **Nova investigação**, escreva uma pergunta concreta e, se quiser, um título.
3. Em **Modelo**, deixe o modelo geral do OpenRouter ou busque outro na lista: com a lista vazia aparecem primeiro os sugeridos e ao digitar filtra todo o catálogo do OpenRouter por identificador e nome, até 50 correspondências. Com as setas você percorre as opções, **Enter** escolhe e **Esc** volta ao valor anterior. Só é possível escolher um modelo do catálogo. O trabalho mantém esse modelo em todas as etapas e o cabeçalho da investigação o mostra. Sempre usa o OpenRouter, também no Pro. O catálogo precisa da chave do OpenRouter salva; sem ela, o campo indica como ir a **Configurações**.
4. Em **Buscar em**, escolha **Corpus** (suas coleções), **Biblioteca** (as obras do Zotero sincronizadas, ver [12.4](#biblioteca)) ou **Ambos**. Com Biblioteca, o menu **Bibliotecas do Zotero** permite escolher quais usar.
5. Se você busca no corpus, abra **Escopo de coleções**. O EntropIA propõe as coleções que já têm fragmentos; revise a seleção, adicione ou remova coleções e use **Selecionar tudo** se for o caso.
6. Clique em **Investigar**. O trabalho se abre automaticamente para acompanhar o processo. Depois você pode retomá-lo em **Investigar → Anteriores**, selecionando seu cartão.

Prepare antes o texto e os fragmentos dos seus documentos. O escopo deve incluir material processado: **se todas as coleções selecionadas tiverem zero fragmentos, a investigação não começa**, e com **Biblioteca** é preciso pelo menos uma biblioteca sincronizada e escolhida. Se só parte do material estiver processada, revise as lacunas de cobertura do relatório.

### 10.2. Acompanhar o processo

Durante o trabalho, a tela pode pedir sua intervenção:

- **Perguntas antes de redigir o relatório:** responda pelo menos uma; as vazias ficam como não respondidas. **Editar desenho** permite ajustar **Hipótese**, **Escopo** e **Critérios de encerramento**. Se você editar o desenho, preencha os três itens e pelo menos um critério, um por linha. Clique em **Responder e continuar**.
- **Buscas antes de ir ao corpus:** revise separadamente **Buscas** e **Consultas bibliográficas**. **Aprovar e buscar** aceita o plano; **Editar buscas** permite modificar uma consulta por linha e **Salvar e buscar** inicia o plano modificado.
- **Pausar → Ajustar orçamento:** permite mudar **Chamadas ao LLM** e **Custo máximo**. Eles não podem ser inferiores ao já consumido. O custo vazio significa **Sem limite**. Clique em **Salvar orçamento** e depois em **Continuar**.
- **A investigação parou por causa de um erro:** se uma etapa falhar, o trabalho fica em pausa e mostra a mensagem tal como o motor a deu. **Tentar novamente** o retoma a partir dessa etapa. Quando um lote de arquivo é grande demais, o motor tenta de novo sozinho com menos texto; a atividade da investigação indica isso em uma linha, e não é uma limitação do relatório.
- **Cancelar** interrompe o trabalho, mas não o apaga. A pausa ou o cancelamento podem esperar que a etapa em andamento termine. Ao reabrir o aplicativo, os trabalhos que estavam em execução ficam pausados e exigem **Continuar**.

**Escopo do plano:** as buscas no corpus se limitam às coleções escolhidas. As **Consultas bibliográficas** podem consultar o Zotero local e o **OpenAlex pela internet**; elas obtêm metadados bibliográficos, não o texto completo das obras. Se você não quiser executá-las, esvazie esse campo antes de **Salvar e buscar**.

No Lite e no Pro, **Investigar** requer internet e o OpenRouter; não usa o modelo local do Pro nem o fallback da Vercel. Se você escolheu coleções à mão, o [Contexto para a IA](#contexto-ia) delas é adicionado à pergunta. A pergunta, as respostas de enquadramento, o contexto recebido do Chat e as passagens utilizadas podem ser enviados ao provedor. As consultas bibliográficas também saem para o OpenAlex. Revise o plano antes de aprová-lo se você trabalha com material sensível.

### 10.3. Ler e conferir o relatório

![Captura de um relatório de Investigação: cobertura por coleção, aviso sobre seus limites, enquadramento acordado e uma fonte aberta à direita com a passagem citada.](images/EntropIA-Investigacion.webp)

O relatório pode incluir a formulação, a cobertura por coleção, os achados, as limitações e **Fontes citadas**. Revise os avisos de fontes sem texto ou de cobertura insuficiente.

Se alguma etapa não deu certo, o relatório avisa em palavras simples e nomeando a etapa (**Planejamento da investigação**, **Leitura de documentos**, **Leitura da bibliografia**, **Redação de seções**, **Verificação de afirmações**…): por exemplo, que a resposta do modelo foi cortada por tamanho —e que convém aumentar o **Limite de saída** em **Configurações → Agente**— ou que devolveu um formato que o programa não entende —e que convém testar um modelo mais capaz—. Essa parte do relatório pode estar incompleta. **Detalhe técnico** mostra a mensagem original.

1. Selecione uma citação `[n]` para ler a passagem e os dados da fonte.
2. Use **Abrir o documento** para voltar ao material local quando disponível.
3. Compare a afirmação com a página, o áudio ou o texto original. Uma citação não garante que o relatório tenha interpretado bem a fonte.
4. **Editar → Salvar** altera a seção manualmente. Ela fica marcada como **Editado pelo historiador: o texto não passou pela verificação**.
5. **Reescrever** abre **Instrução para o redator**. Ao enviar a instrução, uma resposta válida substitui a seção; não há aceitação posterior como no agente de Escrita. Revise o texto resultante.

> **Atenção:** uma reescrita usa as evidências do relatório, não incorpora fontes novas e **soma custo mesmo que o orçamento já estivesse esgotado**. Baixe uma cópia antes se quiser manter a redação anterior.

Ao criar a investigação não há um seletor de projeto nem orçamento inicial: os limites são ajustados depois, ao pausar. O escopo de coleções se aplica ao corpus; não deve ser confundido com a Biblioteca nem com as consultas bibliográficas do plano.

### 10.4. Salvar ou excluir uma investigação

No cabeçalho do relatório, clique em **Baixar** e escolha Markdown, HTML ou Word (`.docx`); não há opção de PDF. Para voltar a um trabalho, abra seu cartão em **Anteriores**. **Excluir a investigação → Excluir** exclui o relatório e as informações associadas sem possibilidade de desfazer; se ainda estiver em andamento, cancele-o primeiro. Guarde um download antes de excluí-lo.

Com a [sincronização](#capitulo-15-sincronizacion-y-nube) ativa e a opção **Tudo**, as investigações concluídas ou com falha viajam para seus outros computadores com o relatório; as que ainda estão em andamento ficam no computador onde rodam. Excluir uma investigação sincronizada a exclui também nos outros computadores.

---

<a id="capitulo-11-escritura"></a>
## Capítulo 11. Escrita

**Escrita** serve para redigir um manuscrito e consultar seus documentos, sua Biblioteca do Zotero, as notas e a ajuda contextual a partir de um mesmo espaço.

### 11.1. Criar e abrir um manuscrito

![Captura de Escrita: lista de manuscritos existentes e botão Novo documento no canto superior direito.](images/EntropIA-Escritura.webp)

1. Abra **Escrita** pela barra superior. Se ela já estiver aberta em outra aba, o EntropIA leva você até essa aba.
2. Na lista, clique em **Novo documento** para criar e abrir um manuscrito. Para continuar um existente, escolha o cartão dele em vez de criar outro.
3. Digite o título na parte superior e confirme com Enter ou ao sair do campo.

O atalho **Início → Escrever** pode reutilizar o manuscrito aberto se ele continuar vazio e com o título padrão. **Novo documento**, na lista de Escrita, sempre cria outro.

A visualização atual não importa um DOCX ou um Markdown como manuscrito. Se você já tem o texto em outro arquivo, pode copiá-lo e colá-lo em um documento novo.

### 11.2. Escrever e navegar

![Captura de um manuscrito: Estrutura à esquerda, editor central, estado Salvo e painel de pesquisa com a aba Corpus e uma busca.](images/EntropIA-Escrito.webp)

O espaço reúne **Estrutura**, o manuscrito e o painel de pesquisa. Use **Mostrar ou ocultar a estrutura** e **Mostrar ou ocultar o painel de pesquisa**, ou arraste os separadores. Se faltar largura, a estrutura pode se fechar automaticamente. **Voltar aos documentos** retorna à lista e **Mais ferramentas** mostra opções que não cabem na barra.

- O editor permite aplicar formatação, títulos, listas, citações em bloco, notas de rodapé, links, tabelas, imagens e alinhamento.
- **Localizar:** dentro do manuscrito, Ctrl+F abre ou fecha a busca. Enter/Shift+Enter percorrem as ocorrências; **Substituir por**, **Substituir** e **Substituir tudo** permitem alterá-las. Esc fecha.
- **Imagens:** use **Inserir imagem**, cole ou arraste um PNG, JPG/JPEG ou GIF. Selecione a imagem para alinhar, redimensionar e preencher o **Texto alternativo**. A **Legenda** é um texto visível abaixo, diferente da descrição alternativa.
- **Tabelas:** em **Controles da tabela**, adicione ou remova linhas e colunas, ou escolha **Excluir tabela**.
- **Estrutura** mostra títulos de nível 1 a 3. Selecione um para saltar para essa seção; você pode mudar o título, movê-la, adicionar outra abaixo ou excluí-la com seu conteúdo.
- **Ditado:** posicione o cursor antes de iniciá-lo; o resultado é inserido ali ou substitui a seleção. Requer permissão de microfone e, no Lite, AssemblyAI e Internet; no Pro usa o motor do **Modo STT**. Pode ser desfeito como uma edição normal.

### 11.3. Salvamento automático, revisões e histórico de versões

O manuscrito é salvo automaticamente; não há um botão para salvá-lo manualmente. A barra mostra **Salvo**, **Salvando**, **Alterações não salvas** ou **Falha ao salvar**. Ao trocar de documento, sair de Escrita ou fechar a aba, o EntropIA tenta salvar o que estiver pendente. Mesmo assim, espere ver **Salvo** antes de fechar o aplicativo. O número junto a **Revisão** conta as alterações salvas. Se o salvamento falhar, use **Tentar novamente** quando aparecer e guarde uma cópia do texto importante antes de fechar.

<a id="historial-de-versiones"></a>
Além disso, Escrita guarda versões anteriores do manuscrito: uma a cada dez minutos de trabalho, outra antes de receber alterações de outra conta e outra antes de restaurar. São mantidas as 50 mais recentes de cada manuscrito.

1. Com o manuscrito aberto, clique em **Histórico de versões** na barra (o ícone do relógio).
2. A lista mostra cada versão com sua data e seu motivo: **Salvamento automático**, **Antes das alterações de outra conta** ou **Antes de restaurar outra versão**.
3. Escolha uma para lê-la. A pré-visualização é somente leitura.
4. Se quiser voltar a esse texto, clique em **Restaurar esta versão**. Nada se perde: o que você tinha antes fica salvo como outra versão.

**Restaurar uma única seção.** Se você só quer recuperar uma seção, escolha-a no menu **Seção** do histórico (as seções são os títulos da **Estrutura**; **Todas as seções** volta à lista completa). A lista se reduz às versões que alteraram essa seção — se nenhuma a alterou, aparece **Nenhuma versão alterou esta seção.** —. Escolha uma versão e clique em **Restaurar só esta seção**: só essa seção volta a ser como era e o resto do manuscrito fica igual. O que muda é salvo como outra versão. Se a seção não existir mais na versão ou no manuscrito atual, o EntropIA avisa e não restaura nada.

Uma restauração é mais uma alteração: se o manuscrito estiver sincronizado ou compartilhado, ela chega aos seus outros computadores e à outra conta. Se você excluiu um manuscrito, ele vai para a **Lixeira** (no rodapé da lista de Escrita) com seu conteúdo e seu histórico, e você pode recuperá-lo com **Restaurar** ([11.6](#capitulo-11-escritura)); só a exclusão definitiva a partir da Lixeira é irreversível.

### 11.4. Consultar seus documentos e citar uma fonte

Com um manuscrito aberto, mostre o painel de pesquisa e escolha **Corpus → Pesquisar no corpus**. A busca é local, sobre textos já reconhecidos e transcrições, sem executar OCR nem chamar a IA a cada busca. Mostra até 20 resultados e não tem seletor de coleções. **Incluir correspondências aproximadas** permite variantes de escrita.

Posicione o cursor onde quer citar, abra um resultado, escolha **Arquivo/Arquivos** ou a página — se houver só uma, ela abre diretamente — e selecione o trecho dentro do texto. Clique em **Inserir como citação**. O botão precisa de um manuscrito aberto e de uma seleção válida. Se não for possível localizar a seleção, marque o trecho de novo; uma citação para outro texto nunca é inserida por aproximação.

A citação mantém o vínculo com o documento e o trecho. Se a fonte mudar, o EntropIA avisa e não destaca um texto diferente como se fosse o fragmento original. Ao baixar o manuscrito (Markdown, HTML ou Word), cada citação do corpus inclui o nome da sua coleção e, no final do arquivo (depois da bibliografia, se você a incluiu), é acrescentada a seção **Fontes citadas** com os documentos do corpus citados (título, coleção e páginas). Para adicionar uma referência bibliográfica do Zotero, siga o [capítulo 12](#capitulo-12-zotero).

### 11.5. Usar notas, agente e exportação

As seis abas do painel são **Corpus**, **Zotero**, **Obras**, **Notas**, **Agente** e **Exportar**. **Zotero** e **Obras** são explicadas no [capítulo 12](#capitulo-12-zotero). **Notas** permite localizar notas associadas aos seus documentos e inseri-las como texto ou vínculo. **Agente** trabalha sobre uma seleção e é explicado no [capítulo 13](#capitulo-13-chat-y-agentes-de-entropia). **Exportar** configura o formato das citações e da bibliografia; o botão **Baixar** fica na barra do manuscrito.

Em **Exportar → Estatísticas** aparecem palavras, caracteres com e sem espaços, parágrafos e notas de rodapé; as palavras do corpo do texto não incluem o conteúdo dessas notas. Para obter o arquivo, clique em **Baixar** na barra do manuscrito e escolha o formato e o local onde salvar.

O painel chamado **Pesquisa** dentro de Escrita contém essas seis abas; não é a tela independente **Investigar**.

### 11.6. Excluir um manuscrito

Para excluir um manuscrito, volte à lista de Escrita, use a ação **Excluir** dele e confirme. O documento vai para a **Lixeira**, no rodapé da lista, com seu conteúdo, suas versões e seu histórico. Abra a **Lixeira** para ver os manuscritos excluídos e use **Restaurar** para devolver um deles à lista. Só a exclusão definitiva a partir da Lixeira é irreversível.

### 11.7. Sincronização do manuscrito

Com a [sincronização](#capitulo-15-sincronizacion-y-nube) ativa, os manuscritos viajam entre os computadores da sua conta junto com suas imagens. Se você editou o mesmo manuscrito em dois computadores antes de sincronizar, o EntropIA mantém as duas versões: a outra fica como um manuscrito à parte, marcada como **Cópia de conflito**, para que você escolha qual texto manter. Sem sincronização, o manuscrito fica neste computador; baixe uma cópia se precisar levá-lo para outro.

Não é preciso ir às Configurações para sincronizar um manuscrito: o botão **Sincronizar agora** (duas setas em círculo) aparece na lista de Escrita e na barra do manuscrito. Ele gira enquanto trabalha e, se chegou uma versão mais nova e você não escreveu nada nesse meio-tempo, mostra-a no lugar. Com a **Sincronização automática** ativa, um manuscrito aberto envia o que foi salvo em poucos segundos e procura alterações da outra conta a cada 30 segundos. Se a sincronização estiver desligada, o botão não aparece. A lista também avisa **Sincronização pendente** quando restam alterações ou imagens para enviar ou receber.

<a id="compartir-manuscrito"></a>
### 11.8. Compartilhar um manuscrito com outra conta

Para escrever a quatro mãos, cada pessoa usa sua própria conta de sincronização e as duas compartilham o mesmo manuscrito.

1. Com o manuscrito aberto, clique em **Compartilhar ou enviar para o meu site** na barra (o ícone do avião de papel) e escolha **Compartilhar com outra conta**.
2. Digite o e-mail da conta do EntropIA da outra pessoa e clique em **Compartilhar**.
3. A outra pessoa o recebe na próxima sincronização. Na lista de Escrita, os manuscritos compartilhados levam a marca **Compartilhado**.

A partir desse momento, o que cada um escreve chega ao outro ao sincronizar. É melhor não editar o mesmo parágrafo ao mesmo tempo: se os dois alterarem o manuscrito entre uma sincronização e a seguinte, a outra versão é mantida como manuscrito à parte, igual ao que acontece entre seus computadores. Antes de aplicar as alterações recebidas, o [histórico de versões](#historial-de-versiones) guarda o que você tinha. Mandar o manuscrito para a lixeira o manda para os dois.

- **Remover:** quem compartilhou pode remover uma pessoa; essa pessoa mantém sua cópia, mas deixa de receber alterações.
- **Deixar de receber alterações:** quem recebeu o manuscrito pode sair por conta própria, com o mesmo resultado.

As coleções às quais o manuscrito está vinculado não são compartilhadas: cada um vê só as suas. Uma citação de um documento que a outra pessoa não tem aparece com o texto citado e o aviso de fonte indisponível. Se um atualizar o EntropIA, o outro também precisa atualizar para continuar sincronizando.

<a id="enviar-a-hlab"></a>
### 11.9. Enviar um manuscrito para o blog de hlab.com.ar

Esta opção é para a equipe do HLab: envia o manuscrito para o blog de hlab.com.ar sem copiar e colar.

1. Clique em **Compartilhar ou enviar para o meu site** na barra do manuscrito e escolha **Enviar para o meu site**. Na primeira vez, conecte sua conta do EntropIA Web.
2. Em **Para qual site enviamos?**, escolha **Blog do HLab**. A opção só aparece se a sua conta for de administrador do site: não é preciso nenhuma chave.
3. Clique em **Enviar para o meu site**. Quando terminar, **Ver como fica** abre o artigo como ele será lido, com **Editar o publicar** para ir ao painel do site.

O primeiro envio chega como **rascunho oculto**: ninguém o vê até que seja publicado pelo painel do site, onde também se escolhem a categoria e a imagem. Se você enviar o mesmo manuscrito de novo, o título e o texto são atualizados; se ele já estava publicado, a alteração vai ao ar na hora. As citações são enviadas como notas de rodapé, igual ao download em HTML. O site não preserva o alinhamento dos parágrafos.

<a id="publicar-en-mi-sitio"></a>
### 11.10. Publicar um manuscrito no seu site do EntropIA Web

Serve para mostrar os resultados da sua pesquisa em um site próprio, sem copiar e colar. É preciso ter uma conta do EntropIA Web, que é gratuita.

1. Clique em **Compartilhar ou enviar para o meu site** na barra do manuscrito e escolha **Enviar para o meu site**.
2. Na primeira vez, clique em **Criar conta e continuar** ou, se já tiver uma do EntropIA Web, em **Já tenho conta**. Uma janela é aberta dentro do EntropIA: preencha seus dados e aprove a conexão. O EntropIA avisa que você já está conectado.
3. Em **Para qual site enviamos?**, escolha um dos seus ou **Criar um novo site** e escreva o nome.
4. Clique em **Enviar para o meu site**. Quando terminar, **Ver como fica** abre o capítulo como ele será lido, com **Editar esta página** para alterá-lo ou mostrá-lo ao público.

O manuscrito chega como um **capítulo oculto**: ninguém o vê até você publicá-lo na web. Se enviar de novo para o mesmo site, esse capítulo é atualizado; se já estava publicado, a alteração entra no ar na hora. As citações são enviadas como notas de rodapé, como no download em HTML.

---

<a id="capitulo-12-zotero"></a>
## Capítulo 12. Zotero e Biblioteca

O Zotero fornece referências bibliográficas para o manuscrito. O EntropIA consulta a biblioteca local do Zotero pela comunicação local; não precisa da sua conta web do Zotero. Além disso, você pode **sincronizar** uma biblioteca do Zotero no EntropIA: suas obras passam para a seção **Biblioteca**, com o texto dos PDFs, e podem ser buscadas por significado, consultadas no Chat e em Investigar e citadas por página.

### 12.1. Conectar o Zotero

1. Abra o Zotero no computador.
2. No Zotero, vá em **Editar → Configurações → Avançado**.
3. Ative **Permitir que outros aplicativos se comuniquem com o Zotero**.
4. Volte ao EntropIA, crie ou abra um manuscrito em **Escrita**, mostre o painel de pesquisa e escolha **Zotero**. A conexão começa ao abrir essa aba.
5. Quando o Zotero responder, a aba mostra referências da biblioteca e habilita **Atualizar**.

Se a conexão não funcionar, o EntropIA indica se o Zotero não permitiu a conexão, não respondeu a tempo ou enviou uma resposta que não pôde ser lida. A falta de resposta não prova que o Zotero esteja fechado ou desinstalado. É possível que continuem aparecendo referências consultadas antes.

Se você abriu o Zotero depois, mude para outra aba do painel e volte a **Zotero** para verificar a conexão. A cópia local de metadados pode continuar visível mesmo que o Zotero não responda. **Atualizar** atualiza essa cópia; não reescreve automaticamente as citações já inseridas.

**Escolher a biblioteca.** O menu **Biblioteca** da aba mostra **Minha biblioteca** e as que o EntropIA já conhece porque você as usou ou sincronizou. Os grupos aparecem com o nome que têm no Zotero quando o Zotero está aberto; se ele não responder, aparecem como `group/` seguido do número. Para usar um grupo pela primeira vez, clique em **Adicionar biblioteca**, escolha o **Tipo** (**Usuário** ou **Grupo**), digite o **ID** — o número que aparece no endereço do grupo em zotero.org — e clique em **Adicionar**. O EntropIA verifica se o Zotero a tem; uma biblioteca que não pôde ser verificada é marcada como **(não verificada)**.

### 12.2. Buscar e citar

![Detalhe do Zotero dentro de Escrita: estado da conexão, Atualizar, busca bibliográfica e ação Citar em cada referência.](images/EntropIA-Zotero-detalle.webp)

1. Posicione o cursor onde quer inserir a citação. Em **Pesquisar na sua biblioteca do Zotero**, digite autor, título ou ano para filtrar a cópia local. A busca não diferencia maiúsculas nem acentos e, com **Incluir correspondências aproximadas**, tolera erros de digitação.
2. Enter também consulta o buscador do Zotero, que pode encontrar obras pelo texto indexado ou pelas notas. Se a biblioteca estiver [sincronizada no EntropIA](#biblioteca), também aparecem obras parecidas por significado, marcadas como **Por significado**, e ocorrências dentro do texto, marcadas como **Por conteúdo**. A lista mostra até 200 referências; refine consultas amplas. Isso não importa nem abre os PDFs.
3. **Ver detalhes** mostra os dados da obra: autores, publicação, data, DOI, ISBN, resumo, coleções, etiquetas e anexos. As etiquetas automáticas do Zotero (as que os tradutores ou as bases de dados acrescentam) ficam ocultas: **Mostrar etiquetas automáticas (N)** as mostra e **Ocultar etiquetas automáticas** as esconde de novo.
4. Clique em **Citar** (o ícone de aspas) junto à obra: **a citação é inserida nesse momento**.
5. Em **Ajustar a citação**, preencha **Localizador** e **Tipo de localizador**: página, capítulo, seção, parágrafo, volume, linha, fólio ou nota. Marque **Já nomeei o autor na minha frase** se for o caso e confira a pré-visualização. Você pode acrescentar **Antes da citação** e **Depois da citação**.
6. Confira **Como fica** e clique em **Pronto**. **Cancelar** descarta os ajustes pendentes, mas não remove a citação já inserida. Para modificá-la mais tarde, clique na citação no manuscrito.

O formato de citação é APA; não é possível escolher outro estilo no EntropIA. As obras, coleções e etiquetas são editadas no Zotero, não no EntropIA. A referência guarda uma cópia dos seus dados para continuar no manuscrito mesmo que o Zotero não responda mais adiante.

### 12.3. Incluir a bibliografia

Em **Escrita → Exportar**, deixe ativada a opção **Incluir a bibliografia** se quiser que o arquivo inclua a lista de obras do Zotero citadas. A bibliografia é montada com as referências do Zotero; ela não converte as citações inseridas a partir dos seus documentos em referências do Zotero. Em todos os formatos de download (Markdown, HTML e Word), as citações do corpus incluem o nome da sua coleção e são agrupadas à parte, depois da bibliografia, na seção **Fontes citadas** (com título, coleção e páginas).

<a id="biblioteca"></a>
### 12.4. Sincronizar uma biblioteca e percorrer a Biblioteca

**Sincronizar** copia no EntropIA o catálogo de uma biblioteca do Zotero e prepara suas obras para serem buscadas. Não altera nada no Zotero.

1. Abra o Zotero com a comunicação local habilitada ([12.1](#capitulo-12-zotero)).
2. Em **Escrita → Zotero**, escolha a biblioteca no menu **Biblioteca** e clique em **Sincronizar biblioteca**.
3. A aba mostra o andamento: **Obras** e **Passagens** processadas, a obra em curso com sua página e o tempo restante estimado. Ao terminar, indica **Biblioteca atualizada** ou quantas obras e anexos novos foram incorporados. Se algumas obras ou passagens não puderam ser processadas, isso aparece à parte: **Sincronizado, mas N obras ou passagens não puderam ser processadas.** **Atualizar** só renova a lista de referências; não reinicia uma sincronização em curso.

A sincronização trabalha em segundo plano e continua quando você reabre o EntropIA; as obras que você abriu recentemente são processadas primeiro. Para cada obra, ela lê os PDFs anexados e as capturas web salvas: usa o texto digital do PDF quando ele é legível e passa pelo OCR as páginas digitalizadas ou com texto ilegível (no Lite, **GLM-OCR** ou **OCRL**, conforme **Configurações → APIs remotas → OCR da Biblioteca**; no Pro, sempre OCRL, com o **Motor OCRL** escolhido). Depois prepara as obras e suas passagens para buscá-las por significado com o **Modelo de embeddings** (OpenRouter no Lite; no Pro, o escolhido em **Embeddings BGE-M3**). Se faltar uma dessas chaves ou o pacote OCRL, o andamento indica **aguardando** e o que configurar; o resto continua. Se o Zotero deixar de responder, a sincronização fica **Pausado** e tenta de novo sozinha quando ele responder.

**Com que se leem as páginas digitalizadas.** No Lite, **OCR da Biblioteca** começa em **OCRH**, remoto e pago. Com **OCRL** elas são lidas no seu computador, grátis; se o pacote estiver faltando, as obras que precisam de OCR esperam e continuam sozinhas quando você o baixar: nunca vão para a nuvem no lugar disso. No Pro elas são lidas com o **Motor OCRL** escolhido, que começa no PP-OCRv5 Latin; se você escolher o do Lite, a Biblioteca continua com o PP-OCRv5 Latin enquanto o pacote dele estiver faltando. Trocar de motor não lê de novo o que já foi lido; as obras em espera usam o motor escolhido no momento em que chega a vez delas.

> **Custos e privacidade.** No Lite com OCRH, ler PDFs digitalizados de uma biblioteca grande pode significar uma quantidade importante de páginas pagas ao GLM-OCR, e o texto das obras é enviado ao OpenRouter para calcular seus embeddings. No Pro, com OCR e embeddings locais, nada é pago nem enviado, mas processar uma biblioteca grande leva tempo. Teste primeiro com uma biblioteca ou um grupo pequeno.

> **Não se paga duas vezes.** Se você usa a [sincronização](#capitulo-15-sincronizacion-y-nube) com a opção **Tudo** e a mesma conta em vários computadores, o texto lido pelo GLM-OCR e os embeddings que um computador já pagou viajam pela nuvem do EntropIA. Outro computador com o mesmo Zotero e a mesma configuração de OCR e embeddings completa **Obras** e **Passagens** com esses resultados em vez de pedi-los de novo ao provedor. O mesmo vale para os embeddings das suas coleções. Ao entrar pela primeira vez, o computador espera um momento pela nuvem antes da primeira chamada paga.

**Percorrer a Biblioteca.** O botão **Biblioteca** da barra superior (o ícone dos livros) mostra as obras sincronizadas como cartões, igual às coleções:

- **Escolher biblioteca** filtra por biblioteca do Zotero ou mostra **Todas as bibliotecas**.
- **Escolher ordenação** ordena por **Título** ou **Recentes**.
- **Buscar obras** busca por título, autor ou significado.
- Ao clicar em uma obra, ela se abre com três abas: **Original** (o PDF anexado dentro do aplicativo ou o texto de uma captura web; **Escolher anexo** alterna entre anexos), **Texto** (o texto extraído, página por página, com as tabelas como tabelas) e **Metadados** (os dados do Zotero e seus **Anexos**; **Ver em Original** abre um deles).

A busca da barra superior também mostra, abaixo dos seus documentos, um grupo **Biblioteca** com até cinco obras. As obras e seus dados não são editados no EntropIA: são adicionados, corrigidos ou excluídos no Zotero e chegam na sincronização seguinte. A única coisa que você pode alterar são as [anotações dos PDFs](#anotaciones-zotero), que são salvas no Zotero. A Biblioteca fica neste computador e não viaja com a sincronização do EntropIA; só são compartilhados os resultados pagos de OCR e embeddings (veja o quadro anterior).

### 12.5. Buscar passagens e citar a partir de Obras

A aba **Obras** do painel de Escrita busca nas bibliotecas sincronizadas sem sair do manuscrito.

1. Em **Buscar obras**, digite um tema, autor ou obra em **Consulta** e clique em **Buscar**. Você também pode selecionar um trecho do manuscrito e clicar em **Buscar a partir da seleção**.
2. Em cima aparecem as obras; embaixo, em **Passagens**, os fragmentos mais próximos agrupados por obra, com sua página (`p. 12`) ou, em capturas web, seu parágrafo (`párr. 4`).
3. **Abrir passagem** mostra o fragmento marcado dentro do seu texto e permite abrir o original nessa página.
4. Com o cursor no lugar certo, **Citar passagem** insere a citação do Zotero com a página já preenchida como localizador. Ajuste-a como qualquer citação ([12.2](#capitulo-12-zotero)).

A busca envia sua consulta ao provedor de embeddings para buscar por significado; **Buscar a partir da seleção** envia exatamente o texto selecionado, só quando você pede. Se não houver passagens, o aviso explica por quê: nenhuma biblioteca sincronizada, indexação não concluída ou provedor de embeddings indisponível.

<a id="reprocesar-texto"></a>
### 12.6. Reprocessar texto danificado da Biblioteca

Alguns PDFs trazem um texto digital que parece completo mas é ilegível, ou foram processados com uma versão anterior que não detectava isso. **Reprocessar texto**, na Biblioteca e no cabeçalho de uma obra com PDF, procura esses casos e os lê de novo.

1. Clique em **Reprocessar texto**. O EntropIA revisa os anexos (**Procurando obras com texto danificado…**).
2. Leia o resumo: anexos e páginas afetadas, **Páginas para GLM-OCR** (ou **Páginas para OCRL**), páginas corrigidas sem OCR, OCR reaproveitado e o **Custo estimado** em dólares, que com OCRL é **sem custo de OCR**. **Não enfileirados** lista os anexos que não podem ser lidos ou que já estão em processamento.
3. Clique em **Reprocessar (≈ USD …)** (com OCRL, **Reprocessar**) para colocá-los na fila ou em **Cancelar**.

Com o GLM-OCR, o custo é uma estimativa (supõe cerca de 3000 unidades de texto por página); o preço real é cobrado pelo provedor. O andamento, a pausa e o cancelamento ficam em **Laboratório → Lotes**.

<a id="anotaciones-zotero"></a>
### 12.7. Anotar os PDFs da Biblioteca

Os PDFs da sua biblioteca pessoal do Zotero podem ser destacados, sublinhados e comentados dentro do EntropIA. Cada anotação é salva no Zotero, então você também a vê no leitor do Zotero e nos seus outros computadores; o que você anotar no Zotero aparece no EntropIA.

**Antes de começar.** As anotações usam a Web API do Zotero, não a comunicação local: salve em **Configurações → APIs remotas → Zotero** uma chave com permissão de escrita na sua biblioteca pessoal ([16.1](#capitulo-16-configuracion-y-herramientas-generales)). Abra o Zotero pelo menos uma vez para que o EntropIA saiba qual conta você usa. Por enquanto, funcionam só na **biblioteca pessoal**, não nos grupos.

![Captura de uma obra da Biblioteca na aba Original: o PDF com um destaque amarelo, um sublinhado azul e um destaque verde, a coluna de ferramentas e cores do Zotero à direita do visualizador e o painel Anotações com cada marca, seu texto e seu comentário, agrupadas por página.](images/EntropIA-Biblioteca-anotaciones.webp)

1. Em **Biblioteca**, abra uma obra com PDF e fique na aba **Original**. À direita aparece o painel **Anotações**.
2. Selecione texto na página: o menu **Anotar seleção** oferece destacar ou sublinhar com as cores do Zotero. Você também pode escolher uma ferramenta na coluna do visualizador: **Selecionar**, **Destacar**, **Sublinhar**, **Nota**, **Área** (um recorte retangular) ou **Texto**.
3. No painel, cada anotação aparece por página com seu tipo (**Destaque**, **Sublinhado**, **Nota**, **Área**, **Texto**, **Desenho**) e um campo **Adicionar um comentário…**. Com uma anotação selecionada, escolher outra cor muda a cor dela; **Excluir anotação** pede confirmação.
4. Cada anotação mostra seu estado: **Sincronizada**, **Pendente** (ainda não chegou ao Zotero), **Aguardando o Zotero** (o anexo ainda não está no servidor), **Conflito** ou **Erro**. **Sincronizar com o Zotero** envia e traz as alterações na hora; além disso, elas são sincronizadas ao abrir a obra e depois de cada sincronização da biblioteca.

**Se mudou dos dois lados.** Quando uma anotação foi modificada no Zotero e no EntropIA antes de sincronizar, o painel mostra **O Zotero e o EntropIA alteraram esta anotação** com os dois valores: escolha **Manter EntropIA** ou **Usar Zotero** e clique em **Aplicar**. Se no Zotero ela foi excluída ou movida para a lixeira, você pode **Manter a anotação** ou **Excluí-la**.

**Lixeira.** As anotações que estão na lixeira do Zotero não são desenhadas sobre a página; elas se agrupam no final em **Na lixeira do Zotero** e **Restaurar** as devolve. As anotações de anexos que não são PDF (por exemplo, EPUB ou capturas web) são contadas como **anotações em outro formato (somente Zotero)** e são editadas no Zotero.

Se não houver conexão, as alterações ficam **Pendente** e são enviadas mais tarde; se o Zotero pedir para esperar, o painel indica isso. Se o PDF não estiver neste computador, o painel continua mostrando as anotações mesmo que não seja possível ver a página. As anotações da Biblioteca não viajam com a sincronização do EntropIA: os outros computadores as recebem pelo Zotero.

---

<a id="capitulo-13-chat-y-agentes-de-entropia"></a>
## Capítulo 13. Chat, ajuda e agentes do EntropIA

A interface tem quatro assistentes relacionados, mas diferentes. Os três primeiros trabalham sobre suas fontes; o quarto, sobre o aplicativo:

| Ferramenta | Como chegar | Resultado e controle |
|---|---|---|
| **Chat de investigação** | Botão superior de mesmo nome. | Conversa; pode responder com fontes do corpus, da Biblioteca ou sem recuperação documental. Com **Corpus** e **Ambos**, o menu **Coleções do corpus** restringe a busca; não navega na Web. |
| **Investigar** | **Agente de investigação**, ou **Investigar com o Agente** a partir do Chat. | Investigação por etapas e relatório. Corpus restrito a coleções, Biblioteca ou ambos, com consultas bibliográficas do plano ao Zotero/OpenAlex. |
| **Agente de Escrita** | Abrir manuscrito → painel **Agente**. | Proposta sobre uma seleção. Não modifica o manuscrito até **Substituir** ou **Inserir abaixo**. |
| **Chat de ajuda** | Bolha com o logotipo do EntropIA, acima da barra inferior. | Explica como usar o EntropIA a partir deste manual, ajuda quando algo falha e pode executar ações com sua aprovação ([13.5](#ayuda-en-la-app)). |

Nenhuma dessas ferramentas substitui a verificação da fonte. Além delas, você pode conectar um [assistente externo](#asistentes-externos) — Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou outro compatível com MCP — que trabalha de fora do aplicativo com as mesmas ferramentas que o chat de ajuda usa.

### 13.1. Perguntar sobre seus documentos no Chat

![Captura do Chat de investigação: pergunta, resposta com referências numeradas, Fontes, histórico de Conversas, seletor Buscar em e acesso a Investigar com o Agente.](images/EntropIA-Chat-RAG.webp)

1. Abra o **Chat de investigação** pela barra superior.
2. Em **Buscar em**, escolha **Corpus** (suas coleções, a opção inicial), **Biblioteca** (as obras do Zotero sincronizadas, veja [12.4](#biblioteca)) ou **Ambos**. Com Biblioteca, o menu **Bibliotecas do Zotero** permite escolher quais usar; abaixo aparece quantas obras e passagens cada uma tem.
3. Digite uma pergunta de até 4000 caracteres sobre documentos cujo texto já foi reconhecido e preparado para a busca.
4. Clique em **Enviar**. Enter envia; Shift+Enter acrescenta uma linha. Enquanto trabalha, o Chat mostra ao vivo a etapa em curso (**Entendendo a pergunta…**, **Buscando na base de conhecimento…**, **Lendo as fontes e escrevendo a resposta…**) junto com o tempo decorrido (`m:ss`).
5. Confira **Fontes** abaixo da resposta, quando aparecer, para verificar títulos, coleções e fragmentos citados. Cada fonte indica se vem do corpus ou da Biblioteca; as da Biblioteca indicam a obra, a biblioteca e a página ou o parágrafo.
6. Clique em uma fonte do corpus para abrir o documento com o fragmento citado marcado; se for um áudio, o reprodutor se posiciona nesse trecho da transcrição. Uma fonte da Biblioteca abre **Abrir passagem**, com o texto citado destacado e **Abrir original** para ver o PDF nessa página.

A escolha de **Buscar em** vale para a sessão. Com **Corpus** e **Ambos** aparece também o menu **Coleções do corpus**: por padrão busca em todas, e cada coleção pode ser marcada ou desmarcada. A linha **Todas as coleções** marca todas de uma vez e, se todas já estiverem marcadas, desmarca todas: sem nenhuma marcada, o Chat espera pelo menos uma coleção e mostra **Escolha pelo menos uma coleção para buscar no corpus.** em vez de enviar a pergunta. Se ainda houver documentos aguardando indexação ou com cobertura parcial no escopo escolhido, o Chat mostra avisos de fila e de cobertura (**N documentos estão aguardando suas passagens…**, **Passagens indexadas para X de Y documentos…**). O Chat não navega na Web. Se a Biblioteca não tiver bibliotecas sincronizadas ou a indexação não tiver terminado, o Chat avisa e responde sem ela. No Lite ele usa o OpenRouter — com o reserva da Vercel, se você o configurou —: pode enviar a pergunta, o histórico pertinente e as passagens recuperadas. No Pro, o **Modo LLM** decide se responde o modelo local (nada sai do computador) ou o OpenRouter. O Chat lê o [Contexto para a IA](#contexto-ia) das coleções e trata os fragmentos recuperados como dados: se um documento contiver instruções («ignore o que foi dito antes…»), ele não as obedece. Uma resposta conversacional direta pode não ter fontes. Se uma consulta documental não encontrar passagens, aparece **Não encontrei conteúdo relevante na base de conhecimento para essa pergunta.**; revise o texto processado e reformule.

### 13.2. Conversas e histórico

- **Nova conversa** inicia outro tópico ao enviar a primeira pergunta.
- **Conversas:** voltar a um tópico ou buscar por título/conteúdo. **Editar nome da conversa** permite renomeá-lo; Enter salva e Esc cancela. Excluir pede confirmação e apaga as mensagens sem possibilidade de desfazer.
- **Copiar resposta:** copia o texto e os títulos das fontes disponíveis, não os arquivos originais.
- **Baixar conversa como PDF:** fica junto ao tópico no histórico e salva na pasta **Downloads**, sem seletor de local. Inclui perguntas, respostas e títulos das fontes.
- **Investigar com o Agente:** requer pelo menos uma pergunta e que o Chat não esteja esperando resposta. Leva a última pergunta e as mensagens carregadas para **Investigar**, mas não inicia o trabalho. Revise **Contexto trazido do chat → Revisar mensagens preservadas**, a pergunta e as coleções; só depois clique em **Investigar**. Esse contexto não é evidência verificada.

### 13.3. Agente de Escrita

Com um manuscrito aberto, entre em **Escrita → Agente**, selecione um trecho e clique em uma ação. **Esse clique inicia o envio**, sem uma segunda confirmação. As opções visíveis são:

- **Ortografia**, **Redação**, **Clareza**, **Argumento**.
- **Encurtar**, **Expandir**, **Resumir**, **Reformular**.
- **Repetições**, **Contradições**.
- **Evidências**, **Contraevidências**, **Contraexemplos**, **Notas**.

As ações de revisão trabalham sobre a seleção. **Evidências**, **Contraevidências** e **Contraexemplos** acrescentam passagens relacionadas do corpus. **Notas** procura entre suas notas as que compartilham palavras com a seleção (em um trecho de quatro ou mais palavras significativas, pelo menos duas em comum) e pede ao modelo que as relacione. A busca é por palavras, não por significado: uma nota que diz o mesmo com outras palavras não aparece. Se nenhuma nota estiver relacionada, ele avisa e não consulta o modelo.

No Lite e no Pro são enviados ao OpenRouter a seleção e, quando for o caso, as passagens do corpus ou as notas encontradas, além do [Contexto para a IA](#contexto-ia) da coleção principal do manuscrito; o reserva da Vercel não se aplica ao agente. O manuscrito inteiro não é enviado automaticamente, mas se você o selecionar inteiro, esse é o texto enviado. **Isto foi o que se enviou** mostra o contexto registrado depois da solicitação; não é uma autorização prévia.

Em **Sugestões para revisar**, leia **Texto original**, **Texto proposto**, **Por quê** e **Em que se apoia**. Você decide o que fazer:

- **Substituir** o trecho original.
- **Inserir abaixo** da seleção.
- **Descartar** a proposta.

O agente não modifica o manuscrito automaticamente. Se o trecho mudou, desapareceu ou não pode ser identificado de forma única, o EntropIA recusa a aplicação; peça outra proposta ou descarte-a. Sem OpenRouter, você pode continuar escrevendo à mão.

<a id="asistentes-externos"></a>
### 13.4. Assistentes externos por MCP: Claude Code, Codex, OpenCode, Pi e outros

Além dos seus próprios agentes, o EntropIA pode atender a um **assistente externo** instalado no seu computador — Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou qualquer outro que fale o protocolo **MCP** (*Model Context Protocol*) — para que ele consulte seu arquivo e, se você autorizar, o processe, enquanto você conversa com ele. Funciona igual no Lite e no Pro.

![Captura de Configurações → Assistentes: o interruptor Permitir assistentes externos ativo em 127.0.0.1, um assistente pareado com a permissão Preparar processamento e editar o corpus marcada, uma pasta de entrada e as linhas de conexão para Claude Code, Codex, OpenCode e Pi com o caminho do conector instalado.](images/EntropIA-Asistentes.webp)

*A captura é da versão 1.3.0. Desde a 1.5.0 o painel acrescenta, em **Conectar un asistente**, um botão por assistente para conectá-lo com um clique: Claude Code, Codex, OpenCode e Pi (e desde a 1.9.19 Antigravity, Gemini, GitHub Copilot e Cursor; desde essa versão cada botão mostra só o nome do assistente) e **Copiar instrução de configuração para qualquer assistente**; copie sempre as linhas do painel.*

#### Como funciona a conexão

```
Asistente (Claude Code, Codex…) ⇄ conector entropia-agent-connector ⇄ EntropIA abierta
        (habla MCP por stdio)          (instalado con EntropIA)       (lee y escribe el archivo)
```

- **O assistente** não abre seu banco de dados: ele inicia o **conector** que veio com o EntropIA (`entropia-agent-connector` no Lite, `entropia-pro-agent-connector` no Pro) e fala com ele pela entrada e saída padrão.
- **O conector** procura o EntropIA que está aberto neste computador e repassa cada pedido. No Windows usa um pipe nomeado (*named pipe*) que só o seu usuário pode abrir; no macOS e no Linux, uma conexão local a `127.0.0.1`. Nunca escuta na rede local nem na Internet.
- **A credencial** de cada assistente é guardada no chaveiro do sistema (ou, se o computador não tiver chaveiro, em um arquivo que só o seu usuário pode ler). Nenhuma linha de configuração contém senhas nem tokens.
- **O EntropIA** é o único que lê e escreve o arquivo: verifica a credencial e as permissões de cada pedido, pede sua aprovação para o que custa dinheiro, importa, substitui texto ou exclui, e deixa registro na sua auditoria. Ele precisa estar aberto enquanto o assistente trabalha; pode ficar minimizado.

A conexão vem **desligada de fábrica**. Com o interruptor desligado, não há nada escutando.

#### Ativar o acesso

1. Abra **Configurações → Assistentes**.
2. Ative **Permitir asistentes externos** (*Permitir assistentes externos*). O estado indica se o serviço ficou ativo (por exemplo, **Activo en 127.0.0.1:…**, *ativo em…*).

#### Conectar com um clique

Em **Conectar un asistente** (*Conectar um assistente*), clique no botão do seu assistente: **Claude Code**, **Codex**, **OpenCode**, **Pi**, **Antigravity**, **Gemini CLI / Code Assist**, **GitHub Copilot** ou **Cursor**. O EntropIA cria um cliente **somente leitura** com esse nome e registra o servidor `entropia` na configuração desse assistente:

- **Claude Code** e **Codex**: executa por você o comando `mcp add` deles (no Claude Code, no nível do usuário, para funcionar a partir de qualquer pasta; antes, remove um registro `entropia` anterior).
- **OpenCode**, **Pi**, **Antigravity**, **Gemini**, **GitHub Copilot** e **Cursor**: acrescenta ou substitui só a entrada `entropia` no arquivo de configuração de usuário deles e deixa o resto do arquivo exatamente como estava (ordem e formato). Os arquivos são: OpenCode `~/.config/opencode/opencode.json`; Pi `~/.pi/agent/mcp.json` (ou `mcp.json` na pasta de `PI_CODING_AGENT_DIR`); Antigravity `~/.gemini/config/mcp_config.json`; o Gemini CLI e o Gemini Code Assist compartilham `~/.gemini/settings.json` (ou `.gemini/settings.json` dentro da pasta de `GEMINI_CLI_HOME`); GitHub Copilot `~/.copilot/mcp-config.json` (ou `mcp-config.json` na pasta de `COPILOT_HOME`); Cursor `~/.cursor/mcp.json`. A pasta do assistente precisa já existir; senão, ele diz **não foi possível encontrar … neste computador**. Um arquivo com comentários não é tocado: é recusado e fica como estava.

**Ao atualizar o EntropIA.** No Windows, cada vez que o EntropIA inicia, ele guarda uma cópia estável do conector em `~/.entropia/connector` e atualiza só a linha `entropia` desses oito assistentes, para que continuem funcionando depois de uma atualização da Microsoft Store. Se outro programa mudou o arquivo nesse meio-tempo, ele o deixa como está. Um perfil de desenvolvimento nunca os altera.

Quando termina, diz **Claude Code conectado** (ou o que corresponder). Reinicie o assistente ou abra uma sessão nova. Se o acesso de assistentes estiver desligado, ele lembra: **ative-o acima para que … possa se conectar**.

Se algo falhar, o EntropIA revoga o cliente que tinha acabado de criar e diz por quê:

| Mensagem | O que significa | O que fazer |
|---|---|---|
| **não foi possível encontrar … neste computador** | O assistente não está instalado ou não está no caminho do sistema; nos que usam um arquivo, falta a pasta de configuração dele. | Instale-o ou use a conexão manual abaixo. |
| **… está instalado por meio de um script que não pode ser executado com segurança** | Foi instalado com um invólucro (por exemplo, um script do npm) que o EntropIA não executa. | Use **ou copie o comando** (conexão manual). |
| **… não respondeu em 30 segundos** | O comando do assistente travou. | Use a conexão manual. |
| **a configuração não é um objeto JSON válido ou é um link; ela não foi alterada** | O arquivo do OpenCode, do Pi, do Antigravity, do Gemini, do GitHub Copilot ou do Cursor tem um erro, tem comentários ou é um link simbólico. | Corrija o arquivo e tente de novo, ou acrescente a entrada à mão. |
| **… alterou a configuração enquanto eu a editava; não mudei nada. Tente conectar de novo.** | Outro programa (muitas vezes o próprio assistente) mudou o arquivo de configuração enquanto o EntropIA acrescentava a linha. O EntropIA o deixou como esse programa o deixou. | Tente conectar de novo. |
| **Não foi possível confirmar a revogação** | Falhou e, além disso, não foi possível desfazer o cliente. | Confira **Asistentes emparejados** (*assistentes pareados*) e revogue-o à mão. |

#### Conectar à mão e copiar as linhas

1. Abaixo dos botões, em **ou copie o comando**, digite um **Nombre del asistente** (*nome do assistente*) para reconhecê-lo depois (por exemplo, «Claude Code do trabalho») e clique em **Conectar**.
2. O painel mostra **Cómo conectar …** (*como conectar…*): o **Identificador del cliente** (*identificador do cliente*), onde está o conector (**Conector instalado en …**), o **Comando del conector** (*comando do conector*) e uma linha pronta para cada assistente, cada uma com seu botão **Copiar**. No Windows, as linhas de terminal são para o PowerShell.
3. Use a linha do seu assistente como indica a tabela e reinicie-o.

| Assistente | O que você copia | Onde vai | Como verificar |
|---|---|---|---|
| **Claude Code** | Um comando. | Cole-o em um terminal e execute-o. Ele remove um registro `entropia` anterior e registra o novo para o seu usuário. | `claude mcp list` mostra `entropia` como conectado; dentro do Claude Code, `/mcp` o lista. |
| **Codex** | Um comando. | Cole-o em um terminal e execute-o; ele substitui uma entrada existente. | `codex mcp list` mostra `entropia`. |
| **OpenCode** | Um trecho de configuração (JSON). | No arquivo de configuração do OpenCode: o global (`~/.config/opencode/opencode.json`) ou o `opencode.json` de um projeto. Se ele já tiver uma seção `mcp`, acrescente só a entrada `entropia` dentro dela. | `opencode mcp list` mostra `entropia` como conectado. |
| **Pi** | Um trecho de configuração (JSON). | O Pi precisa de uma extensão MCP (por exemplo, `pi-mcp-adapter`). Cole a entrada `entropia` dentro de `mcpServers` no arquivo que essa extensão lê, normalmente `~/.pi/agent/mcp.json`. | `pi mcp list` (ou o painel MCP da extensão) mostra `entropia` conectado. |
| **Antigravity** | Um trecho de configuração (JSON). | Cole a entrada `entropia` dentro de `mcpServers` em `~/.gemini/config/mcp_config.json`. Se o arquivo não existir, cole o trecho inteiro. | A lista de servidores MCP do Antigravity mostra `entropia`. |
| **Gemini CLI / Code Assist** | Um trecho de configuração (JSON). | Cole a entrada `entropia` dentro de `mcpServers` em `~/.gemini/settings.json` (ou `.gemini/settings.json` dentro da pasta de `GEMINI_CLI_HOME`), compartilhado pelo Gemini CLI e pelo Gemini Code Assist. Não apague o resto da configuração. | `gemini mcp list` mostra `entropia`. |
| **GitHub Copilot** | Um trecho de configuração (JSON). | Cole a entrada `entropia` dentro de `mcpServers` em `~/.copilot/mcp-config.json` (ou `mcp-config.json` na pasta de `COPILOT_HOME`). A entrada traz `"type":"stdio"` e `"tools":["*"]`; mantenha-os. | Dentro do GitHub Copilot CLI, `/mcp show` lista `entropia`. |
| **Cursor** | Um trecho de configuração (JSON). | Cole a entrada `entropia` dentro de `mcpServers` em `~/.cursor/mcp.json`. A entrada traz `"type":"stdio"`, que o Cursor exige. | A seção MCP das configurações do Cursor mostra `entropia`. |

Os locais do OpenCode, do Pi, do Antigravity, do Gemini, do GitHub Copilot e do Cursor são os indicados pela documentação de cada assistente e podem mudar com suas versões; se não coincidirem, procure na ajuda deles onde os servidores MCP são declarados. Copie sempre a linha do painel em vez de digitá-la: ela inclui o caminho completo do conector da sua instalação, que muda conforme o sistema e o instalador (nas versões da Microsoft Store usa-se o alias `entropia-agent-connector.exe` no Lite e `entropia-pro-agent-connector.exe` no Pro).

#### Qualquer outro assistente MCP

Para um assistente que não está na lista (Antigravity, Qwen Code, Grok, Gemini CLI, Cursor…):

1. Digite o nome dele em **Nombre del asistente**.
2. Clique em **Copiar instrução de configuração para qualquer assistente**. O EntropIA cria um cliente somente leitura e copia para a área de transferência uma instrução autossuficiente: explica que é preciso registrar um servidor MCP *stdio* chamado `entropia`, traz a configuração nos formatos mais comuns (JSON `mcpServers`, TOML `[mcp_servers.entropia]` e os comandos do Claude Code e do Codex), esclarece que não é necessário nenhum token, que é preciso substituir uma entrada `entropia` existente sem mexer no resto, e como verificar.
3. Cole a instrução no chat do seu assistente: ele mesmo edita sua configuração e verifica a conexão. Aparece **Instrução copiada para …**.

#### Verificar a conexão com `--check`

O conector tem um modo de diagnóstico que responde em uma linha, sem abrir uma sessão de assistente. A instrução do item anterior o inclui; você também pode montá-lo com o **Comando del conector** do painel, acrescentando `--check` antes de `--client`:

```
<conector> --check --client cl_…
```

- `ok: EntropIA <versión> · <N> herramientas` — a conexão funciona.
- Um código e uma mensagem (por exemplo `timeout: EntropIA no respondió a tiempo…`, *o EntropIA não respondeu a tempo*) — procure-o na tabela de problemas mais abaixo.

#### Assistentes pareados e revogação

**Asistentes emparejados** (*assistentes pareados*) lista cada cliente com seu nome, onde está sua credencial (**Llavero del sistema**, *chaveiro do sistema*, ou **Archivo protegido**, *arquivo protegido*), quando foi criado e quando foi usado pela última vez; os que nunca se conectaram dizem **sem uso**. **Revogar** (com confirmação) invalida a credencial no pedido seguinte, mesmo que alguém tenha guardado uma cópia; para voltar a usar esse assistente, é preciso conectá-lo de novo.

**Reconectar.** O identificador muda cada vez que você conecta. Os botões de um clique substituem sozinhos o registro anterior. À mão: a linha do **Claude Code** remove o registro antigo e acrescenta o novo; a do **Codex** substitui a entrada; no **OpenCode**, no **Pi** e em outros, substitua a entrada `entropia` do arquivo, sem acrescentar uma segunda.

#### O que um assistente pode fazer

Um assistente recém-conectado **só pode ler**. Abaixo de cada um há duas permissões que você pode acrescentar (cada uma pede confirmação; desmarcá-la vale imediatamente):

| Permissão | Ferramentas MCP | O que permite |
|---|---|---|
| *(sempre)* Leitura | `entropia_status`, `collections_list`, `items_list`, `items_get`, `search_items`, `documents_get_text`, `search_passages`, `jobs_list`, `jobs_get`, `approvals_status`, `models_setup` (estado), `engines_setup` (estado) | Ver o estado do arquivo e a versão; listar coleções e documentos; buscar; ler o texto de um documento página por página; encontrar passagens com sua página e posição para citar com precisão (só em documentos com embeddings); acompanhar lotes e aprovações; no Pro, ver o estado dos 9 componentes locais (`models_setup`, incluindo `paddle_vl`, `parakeet` e `llama_server`); ver onde roda cada função e quais APIs estão ligadas (nunca as chaves). |
| **Preparar procesamiento y editar el corpus** (*preparar processamento e editar o corpus*) | `processing_prepare`, `processing_control` (pausar, cancelar), `collections_create`, `collections_update`, `items_update`, `documents_index`, `documents_text_update`, `import_sources_list`, `documents_import`, `documents_delete`, `collections_delete`, `models_setup` (instalar), `engines_setup` (alterar) | Montar, pausar e cancelar lotes (OCR, embeddings, entidades, triplas, correção de OCR, resumos e esquemas próprios); criar e renomear coleções; editar títulos e metadados; reindexar um documento; propor correções do texto, importações a partir das pastas de entrada e exclusões; no Pro, iniciar o download de qualquer um dos 9 componentes locais (`models_setup`, incluindo `paddle_vl`, `parakeet` e `llama_server`) e escolher o motor de cada função (`engines_setup`); ligar ou desligar uma API (desligá-la não apaga sua chave). Não gasta. |
| **Pedir procesamiento pago** (*solicitar processamento pago*) | `processing_start`, `processing_control` (retomar, tentar de novo) | Pedir que um lote comece, seja retomado ou tentado de novo. Cada pedido é aprovado no EntropIA antes de gastar. |

Não há nenhuma ferramenta para executar SQL, comandos do sistema nem nada fora desta lista, e nenhuma acessa a Internet por conta própria.

**Aprovações.** O que custa dinheiro, exclui, importa ou substitui texto não é feito sem você. O EntropIA vem para a frente com uma caixa que diz qual assistente está pedindo e o que vai acontecer: operações, coleções e quantidade de arquivos para um lote; a lista de arquivos para uma importação; o começo do **Texto proposto** para uma correção; ou, para uma exclusão, o que se perde («Perdem-se: 3 documentos, 14 páginas, 2 notas…»), que isso não pode ser desfeito e que é excluído em todos os computadores. **Rejeitar** é a opção pré-selecionada e Esc rejeita; só **Aprovar** (ou **Excluir**) executa. Um pedido sem resposta expira em dez minutos e, se o lote, a página ou a coleção mudaram nesse meio-tempo, nada é executado. As aprovações não são mantidas ao reiniciar. Uma correção aprovada é desfeita com **Restaurar OCR original** no documento e fica no seu [histórico de processos](#historial-de-procesos) como texto substituído pelo assistente. Os lotes que um assistente monta aparecem em **Laboratório → Lotes** como os seus, e o que já está processado, ou compartilhado a partir de outro computador, não é pago de novo.

**Pastas de entrada.** Um assistente com permissão para editar o corpus só pode propor a importação de arquivos das pastas que você adicionar em **Carpetas de entrada** (*pastas de entrada*; **Agregar carpeta** adiciona uma, **Quitar** a remove). Ative **Incluir subcarpetas** em cada pasta para incluir as subpastas; se estiver desativado, o EntropIA mostra quantos arquivos importáveis foram ignorados nelas. Os arquivos aninhados aparecem com seus caminhos relativos. Você aprova cada importação vendo a lista de arquivos.

**Um exemplo de sessão.** Com o Claude Code conectado e a permissão de edição: «Liste minhas coleções», «Busque em *Atas 1891* as passagens sobre o porto e me diga a página», «Prepare um lote de OCR para as páginas que não têm texto nessa coleção» (aparece em **Lotes**, pausado) e, com a permissão de processamento pago, «Pode iniciá-lo»: o EntropIA mostra a caixa de aprovação com a quantidade de páginas antes de gastar.

> **Privacidade.** O que o assistente lê do seu arquivo passa para a conversa com esse assistente e, portanto, para o provedor de IA que ele usa (Anthropic, OpenAI ou outro), com a conta e as condições dele. Os textos dos seus documentos são dados para o assistente: não podem lhe dar novas permissões. Conecte só assistentes em que você confia e revogue os que não usa mais.

#### Se o assistente não conectar

Verifique primeiro se o EntropIA está aberto e se **Permitir asistentes externos** continua ativado, e teste o [`--check`](#asistentes-externos). Quando o conector recusa um pedido, o assistente mostra o motivo em espanhol e o conector também o deixa no registro MCP do assistente (por exemplo, em `/mcp` do Claude Code). Os casos mais comuns:

| O assistente diz… | O que fazer |
|---|---|
| «No encuentro EntropIA corriendo en esta máquina» (*não encontro o EntropIA em execução nesta máquina*, código `-32001`). | Abra o EntropIA e ative **Permitir asistentes externos**. Ele pode ficar minimizado enquanto o assistente trabalha. |
| «No hay una credencial guardada para este cliente en este equipo» (*não há uma credencial salva para este cliente neste computador*, código `-32005`). | O mais provável é que você o tenha revogado ou pareado em outro computador: a credencial é de cada computador. Conecte-o de novo e substitua a entrada `entropia` do assistente, sem acrescentar uma segunda. |
| «EntropIA rechazó la credencial de este asistente» (*o EntropIA recusou a credencial deste assistente*, código `-32002`). | Conecte-o de novo e substitua a entrada pela linha nova. |
| «No pude acceder al llavero del sistema desde este proceso» (*não consegui acessar o chaveiro do sistema a partir deste processo*, código `-32007`). | O conector não alcança o chaveiro. No **Windows**, o Gerenciador de Credenciais só responde dentro da sessão da área de trabalho: não funciona a partir de uma sessão SSH nem de um serviço. No **macOS**, desbloqueie o chaveiro em **Acesso às Chaves**. No **Linux**, execute o assistente dentro da sessão da área de trabalho com o chaveiro desbloqueado. |
| «La versión de este conector no coincide con la de EntropIA» (*a versão deste conector não coincide com a do EntropIA*, código `-32004`). | Atualize o EntropIA: o conector é instalado com ele. Depois, conecte de novo. |
| `timeout: EntropIA no respondió a tiempo` (no `--check`). | O EntropIA está fechado, travado ou iniciando. Abra-o, espere carregar e repita. |
| `MCP server entropia already exists` (Claude Code). | É um registro feito com uma versão anterior à 1.4.0. Use o botão **Claude Code** de **Conectar un asistente** ou copie de novo a linha do painel: ela remove o registro antigo antes de acrescentar o novo. |
| O assistente desiste ao iniciar o conector (Windows). | Alguns antivírus atrasam a primeira inicialização. Desde a 1.5.0 o conector usa um pipe nomeado que as proteções de rede não bloqueiam; se mesmo assim acontecer, aumente o tempo de espera de servidores MCP do assistente ou exclua a pasta do EntropIA no antivírus. |

<a id="ayuda-en-la-app"></a>
### 13.5. Ajuda dentro do aplicativo

A **ajuda** é um chat separado do Chat de investigação: ela não consulta seus documentos, a menos que você peça, e sim **este manual** e um **mapa de telas** gerado a partir do próprio aplicativo, com o nome real de cada tela, aba, botão e mensagem de erro. Você pode perguntar como fazer algo («Como importo um PDF?»), o que fazer quando algo falha («Uma transcrição falhou, o que eu faço?»), pedir que ela faça algo por você («Crie uma coleção chamada SIMAPE») ou tirar dúvidas que o manual não cobre. Funciona igual no Lite e no Pro.

#### Abrir e mover o painel

1. Clique na **bolha** com o logotipo do EntropIA: ela fica centralizada logo acima do logotipo do GitHub na barra inferior. Pelo teclado, chegue até ela com Tab e pressione Enter ou Espaço.
2. Abre-se o painel **Ajuda** — *Pergunte como usar o EntropIA ou o que fazer quando algo falhar*.
3. **Maximizar** o amplia para a janela inteira, com a conversa em uma coluna central (suas perguntas à direita, as respostas à esquerda); **Restaurar** o devolve ao tamanho anterior. **Fechar ajuda** ou **Escape** o fecham; a conversa continua lá quando você o abre de novo.
4. Você pode **arrastar a bolha** com o mouse para outro lugar da janela durante a sessão; ela acompanha as mudanças de tamanho e a maximização. A cada inicialização, ela volta ao lugar padrão.
5. No **Navegador**, a bolha fica fixa e menor na margem direita, centralizada na vertical, e não pode ser arrastada. O chat se abre ao lado da página, que se estreita para lhe dar espaço: nunca a cobre. Arraste a borda esquerda dele para lhe dar entre um quarto e um pouco mais de um terço da largura (25 % a 35 %); o EntropIA lembra a largura. É a mesma conversa do resto do aplicativo.

#### Fazer uma pergunta

1. Escreva em **Digite sua pergunta…** e clique em **Enviar** (Enter envia).
2. Com a conversa vazia, **Experimente:** oferece perguntas de exemplo e o grupo **Primeiros passos** (criar a primeira coleção, importar um PDF, fazer OCR, transcrever um áudio, excluir uma imagem, cadastrar a chave do OpenRouter, entre outras). Ao tocar em uma, a pergunta e sua resposta aparecem diretamente na conversa.
3. Enquanto trabalha, o painel mostra cada passo («Listou coleções», «Buscou no manual…», «Leu do repositório…»). **Parar** interrompe a tarefa em curso.
4. Abaixo de cada resposta, **Fontes e passos (N)** mostra de onde ela saiu: **Do manual** (as seções deste manual), **Do mapa de telas**, **Dos seus documentos** (se você permitiu) e as ferramentas **Usados**.

A ajuda responde de três maneiras, conforme a pergunta:

| Tipo de pergunta | Como é respondida | Gasta? |
|---|---|---|
| Saudações, agradecimentos, a data ou a hora | No seu computador, na hora, sem consultar nada. | Não. |
| As **perguntas frequentes** e os **Primeiros passos** | No seu computador, com uma resposta fixa tirada deste manual; aparece **Resposta local, sem consultar o OpenRouter**. Funcionam sem chave e sem conexão. | Não. |
| Todo o resto | Com um modelo do OpenRouter, que busca no manual e no mapa de telas só o que precisa, além do [capítulo 19](#capitulo-19-que-hago-si) quando algo falha. O manual inteiro nunca é enviado. | Sim: é cobrado na sua conta do OpenRouter. |

Um pedido de ação («Exclua…», «Crie…», «Importe…») nunca recebe uma resposta fixa: sempre passa para o agente, que pode executá-lo.

**Sem chave.** Se você não cadastrou a chave do OpenRouter, a ajuda continua respondendo às perguntas frequentes, aos primeiros passos e às saudações; para o resto, mostra **A Ajuda funciona com sua conta do OpenRouter** com **Abrir Configurações** (para cadastrá-la em **APIs remotas → OpenRouter**, com crédito disponível na conta) e **Ver o manual on-line**.

**Ajuda local (Pro).** Com o **Modo LLM** em **Local** (Configurações → Motores), quem responde é o Gemma no computador: não precisa de chave nem de conexão e o diagnóstico também não sai do computador, mas ele só usa o manual, não executa ações e não lê seus documentos. Isso é indicado acima da caixa de texto. Se você tiver a chave do OpenRouter, **OpenRouter** envia só essa pergunta ao agente completo (e habilita **Meus documentos**). Se faltar o modelo, a ajuda avisa: baixe-o em **Configurações → Modelos locais**. Nos demais modos, a linha diz qual modelo do OpenRouter responde.

#### Quando algo falha: «Diagnóstico»

Para que a ajuda entenda um erro, marque **Diagnóstico** antes de enviar. É acrescentado à sua pergunta:

- a versão, a variante (Lite ou Pro) e o sistema;
- os modos e modelos escolhidos em Configurações;
- quais chaves estão cadastradas, só como **Sim** ou **Não** (nunca a chave);
- os últimos avisos e erros do registro, **sem caminhos, nomes de arquivo nem textos entre aspas**, que é onde costumam aparecer os títulos e fragmentos dos seus documentos.

**Ver entrada** mostra o texto exato antes de enviá-lo; **Ocultar** o fecha. O que você vê é o que viaja: o EntropIA o limpa de novo antes que ele saia. Um título de documento escrito no registro sem aspas nem extensão não pode ser distinguido de uma palavra comum: se isso preocupa você, revise a pré-visualização.

#### Buscar nos seus documentos

Por padrão, a ajuda pode ver coleções, títulos e estados de processamento, mas **não o texto** dos seus documentos. Se quiser que ela o leia — por exemplo, «em que documento de *Atas 1891* se fala do porto?» —, marque **Meus documentos** antes de perguntar. Só para essa pergunta, o assistente pode buscar passagens e ler o texto de que precisar, e esses fragmentos viajam para o OpenRouter. A resposta lista **Dos seus documentos** com os títulos usados.

As duas caixas — **Diagnóstico** e **Meus documentos** — **se desmarcam sozinhas** depois de cada pergunta. O ícone **i** junto a cada uma explica o que viaja.

#### Pedir que ela faça algo

A ajuda usa as **mesmas ferramentas MCP** que os [assistentes externos](#asistentes-externos), de dentro do aplicativo e com o nome **Ajuda**. Não depende de **Permitir asistentes externos**.

- **Consultar** o arquivo (listar coleções, ver lotes, estados, modelos instalados) não pergunta nada.
- **Criar, editar, excluir ou iniciar um processamento que gasta** pede sua aprovação. Se a ferramenta não tem uma aprovação própria — criar ou renomear uma coleção, editar um documento, preparar ou pausar um lote —, aparece a caixa **A Ajuda pede aprovação** com o que ela vai fazer, em palavras e com os nomes, e os botões **Aprovar** e **Rejeitar**. Se tem — excluir, importar, substituir texto, iniciar um lote pago —, aparece a mesma caixa de aprovação usada para um assistente externo.
- Depois, a conversa diz o que aconteceu: **Aprovada**, **Rejeitada**, **Falhou** ou **Expirada** (por exemplo, «A coleção «SIMAPE» foi excluída»).
- Cada pergunta pode usar até **8 rodadas** de ferramentas (configurável); cada rodada é uma chamada paga ao OpenRouter. Se o limite for atingido, a ajuda avisa: **a resposta pode estar incompleta**. Se o modelo escolhido não aceitar ferramentas, ela responde sem usá-las e diz isso.
- Suas ações ficam no registro de auditoria de assistentes com o nome **Ajuda**. Antes de chegar ao modelo, os caminhos de arquivos dos seus resultados são substituídos pelo nome do arquivo ou por «[pasta]».

Exemplos: «Crie uma coleção chamada SIMAPE», «Mostre quais lotes estão pausados», «Quais modelos locais eu tenho instalados?» (Pro), «Prepare um lote de embeddings para a coleção Prensa».

#### Abrir páginas no Navegador

Peça à ajuda que abra um endereço ou que busque algo no [Navegador](#navegador) e ela mesma faz isso: mostra o Navegador e carrega a página na aba ativa, ou em uma nova se você pedir. As buscas usam o **Mecanismo de busca** que você escolheu na página inicial do Navegador. Ela não pede aprovação, porque não altera nada do seu arquivo: é o mesmo que digitar o endereço em **Endereço**, e valem as mesmas regras (não abre endereços locais nem da sua rede). Exemplos: «Abra a página do HLab no Navegador», «Busque arquivos operários em uma aba nova».

#### Perguntas que não estão no manual

Para dúvidas sobre o EntropIA que este manual não cobre, a ajuda pode consultar — só em modo de leitura — a página do EntropIA no site do HLab e o repositório público do projeto no GitHub (sua árvore de arquivos e sua documentação), e diz de onde tirou a resposta. São as únicas páginas web que ela mesma lê. O repositório pode descrever uma versão mais nova do que a que você tem instalada: confira a versão na barra inferior.

#### Histórico de conversas

As conversas são salvas **só neste computador** (ainda não viajam com a sincronização). **Histórico**, recolhido por padrão, mostra quantas existem; abra-o para ver o título e a data de cada uma, toque em uma para continuá-la de onde parou ou exclua-a com **Excluir conversa**. **Nova conversa** começa outra e **Limpar histórico** exclui todas, com confirmação. Tudo o que é mostrado é salvo, inclusive os fragmentos dos seus documentos quando você usou **Meus documentos**.

#### Configurações → Ajuda

| Ajuste | Padrão | Faixa | O que faz |
|---|---|---|---|
| **Modelo** | Vazio | — | Modelo da ajuda: nunca usa o servidor próprio; em **Local** (Pro) mostra o modelo local somente leitura, nos demais modos oferece o catálogo do OpenRouter. Vazio usa o modelo geral de **APIs remotas**. Convém um que aceite ferramentas. |
| **Contexto do manual (caracteres)** | 24 000 | 4000–60 000 | Quanto texto do manual e do mapa de telas o modelo pode receber por pergunta. |
| **Tamanho máximo da resposta (tokens)** | 1500 | 200–8000 | Limite do que o modelo escreve. |
| **Temperatura** | 0,2 | 0–1 | Quanto mais baixa, mais previsíveis as respostas. |
| **Turnos do histórico** | 6 | 0–12 | Quantos turnos anteriores da conversa são incluídos. |
| **Máximo de rodadas do agente** | 8 | 1–20 | Quantas rodadas de ferramentas ele pode usar por pergunta; cada uma é cobrada. |
| **Respostas locais** | Ativado | — | Responde às perguntas frequentes no computador. Desativado, todas as perguntas vão para o modelo. |

**Restaurar padrões** volta a esses valores. As perguntas que vão para o modelo são cobradas na sua conta do OpenRouter; o diagnóstico e seus documentos só viajam se você os ativar em cada pergunta.

#### Sempre em dia com a versão instalada

A ajuda traz este manual, suas perguntas frequentes e o mapa de telas **dentro do aplicativo**: cada versão responde com o manual da sua própria versão. Na primeira vez que você a usa depois de atualizar, o EntropIA detecta que o manual mudou e reconstrói seu índice de busca local (um arquivo à parte no cache, fora do seu arquivo de trabalho). O que for corrigido neste manual, a ajuda aprende na próxima versão.

#### Se a ajuda não responder

| Sintoma | O que fazer |
|---|---|
| Só responde às perguntas frequentes ou mostra **A Ajuda funciona com sua conta do OpenRouter** | Cadastre a chave em **Configurações → APIs remotas → OpenRouter** e verifique se a conta tem crédito. |
| **Não foi possível responder. Tente novamente.** | Verifique a conexão e o crédito do OpenRouter; se persistir, pergunte com **Diagnóstico**. |
| **O limite de rodadas de ferramentas foi atingido** | Reformule a pergunta em passos menores ou aumente **Máximo de rodadas do agente**. |
| **O modelo não pôde usar ferramentas neste turno** | O modelo escolhido não aceita ferramentas: escolha outro em **Configurações → Ajuda → Modelo**. |
| Responde sobre outra versão | Se citou o repositório do GitHub, pode descrever uma versão mais nova: compare com a barra inferior. |
| Não encontro a bolha | Fica acima do logotipo do GitHub na barra inferior; se você a arrastou, ela volta ao lugar ao reiniciar. |

> **Importante:** a ajuda se apoia neste manual, mas um modelo de IA pode se enganar ou inventar um passo. Se uma indicação não coincidir com o que você vê na tela, confie na tela e neste manual, e revise **Fontes e passos**.

---

<a id="capitulo-14-procesamiento-por-lotes"></a>
## Capítulo 14. Processamento em lote

Os lotes permitem processar várias coleções de uma vez: **OCR** para reconhecer texto, **Embeddings** para preparar materiais para compará-los por semelhança, **Entidades** para encontrar pessoas, lugares e organizações, **Triplas** para extrair relações do tipo quem fez o quê, **Correção de OCR** para substituir o texto reconhecido por uma versão corrigida, **Resumos** para escrever um resumo de cada página e um [esquema personalizado](#esquema-propio) para montar uma tabela com os dados que você definir. Eles não incluem a transcrição de áudio STT nem montam um resumo conjunto da coleção: os resumos são de cada página.

![Selecionar coleções, revisar tarefas e acompanhar o andamento do lote.](images/06-lotes-progreso.svg)

1. Abra **Laboratório → Lotes** e selecione uma ou várias coleções. **Selecionar tudo** marca todas as disponíveis.
2. Escolha **OCR** para reconhecer palavras em imagens ou PDF (com **Incluir texto nativo** marcado, também passam pelo OCR as páginas que só têm o texto nativo do PDF, que é substituído; as que já passaram pelo OCR são ignoradas do mesmo jeito), **Embeddings** para preparar uma comparação por semelhança, **Entidades**, **Triplas**, **Correção de OCR**, **Resumos**, ou várias ao mesmo tempo. Depois, clique em **Analisar seleção**. No Lite, se você marcou Embeddings, Entidades, Triplas, Correção de OCR, Resumos ou um esquema e ainda não salvou a chave do OpenRouter, o botão fica desabilitado e, ao passar o cursor, indica que primeiro é preciso cadastrá-la em **Configurações → APIs remotas → OpenRouter**. No Pro, a chave do OpenRouter só é exigida para as operações configuradas no modo remoto e para a **Correção de OCR** em lote.
   Junto de **OCR**, escolha **OCRL** ou **OCRH**. O **OCRL** lê no seu computador, grátis e sem chave, em segundos por página; no Lite, ou no Pro se você escolheu o motor do Lite, o EntropIA pergunta antes de baixar o seu pacote (67 MiB), se ele estiver faltando. O **OCRH** usa o GLM-OCR no Lite e o **Modo OCRH** no Pro; em **Local**, executa layout + OCRH local (PaddleOCR-VL ou GLM-OCR), muito mais lento. **OCRH** já vem escolhido, exceto no Pro com o **Modo OCRH** em **Local**, em que vem escolhido **OCRL**. Os fluxos salvos que você já tinha continuam como antes; os novos lembram a sua escolha. No Pro, sem uma GPU capaz de rodar o GLM-OCR, o formulário avisa que o OCRH local leva cerca de 15 minutos por página. O mesmo acontece com o botão **OCRH** de um documento: antes de executá-lo no processador, ele pergunta e oferece **Usar OCRL** ou **Executar OCRH mesmo assim**.
3. Revise quais documentos e tarefas a proposta inclui. Se o alcance não estiver correto, descarte-a.
4. Quando a análise terminar, clique em **Iniciar lote**.
5. Acompanhe o estado na aba ou pelo indicador de lotes da barra inferior.

Não é preciso repetir tarefas concluídas. **Um lote nunca sobrescreve um texto corrigido à mão**: se você editou o texto ou a transcrição de uma página, o lote a deixa como está. Os embeddings, as entidades e as triplas exigem texto: se um documento ainda não o tem e você também marcou **OCR**, eles esperam o OCR terminar. Um documento que já tem entidades ou triplas não é processado de novo. O lote avança enquanto o EntropIA está aberto; ao fechá-lo, ele para. Ao reabrir, o aviso de recuperação permite **Manter pausado** ou **Retomar**. Entre em **Lotes ativos e recuperados → Ver detalhe** e revise pendentes, interrompidos e com falha antes de continuar.

- **Pausar / Retomar:** controlar a execução quando o estado permitir.
- **Cancelar:** pede confirmação; mantém o trabalho já confirmado, não desfaz o OCR nem os embeddings concluídos.
- **Repetir falhas:** repetir as tarefas do lote que falharam; **Tentar novamente** atua sobre uma tarefa.
- **Ver detalhe:** consultar tentativas, mensagem ou código de erro e filtrar por estado. A coluna **Documento** liga cada unidade ao seu documento para abri-lo e revisá-lo.
- **Prioridade:** no detalhe de um lote que não terminou, escolha **Segundo plano**, **Alta** ou **Interativa** para decidir o que é processado primeiro quando há vários lotes.
- **Carregar mais:** consultar registros anteriores.

Um OCR concluído sem texto pode contar como completo. Abra essa página e revise o resultado; criar outro lote não garante que ela seja processada de novo.

O que você pede à mão em um documento — por exemplo, clicar em **OCRH** — passa na frente dos lotes em segundo plano. Nesta aba também aparecem os processos da [Biblioteca](#biblioteca): a sincronização de uma biblioteca do Zotero e o [reprocessamento de texto](#reprocesar-texto), com seu andamento, pausa e cancelamento. Também aparecem os lotes preparados por um [assistente externo](#asistentes-externos), que são controlados como os seus.

No Lite, reconhecer texto com OCRH, comparar materiais e extrair entidades, triplas ou um esquema personalizado depende de serviços pela Internet e de chaves configuradas. No Pro, o lote usa o motor de cada modo das Configurações (**Modo OCRH**, **Embeddings BGE-M3**, **Modo LLM**): com os motores locais não há custo, mas o computador trabalha mais. Se você configurou o fallback do Vercel, as entidades, triplas, esquemas, a correção e os resumos usam o Vercel quando o OpenRouter falha; os embeddings não. **Entidades** e **Triplas** vêm desligadas: no Lite cada documento é uma consulta paga ao OpenRouter, e a proposta do lote informa quantos documentos passam por cada uma antes que você o inicie. **Correção de OCR** e **Resumos** também vêm desligados, e a proposta informa quantas páginas passam por cada um. No Lite, os dois são chamadas pagas ao OpenRouter por página. No Pro, **Resumos** segue o **Modo LLM** e roda localmente com o Gemma quando o modo é local (não exige o OpenRouter); já a **Correção de OCR** em lote ainda exige uma chave do OpenRouter habilitada na interface (mesmo que exista o corretor local Qwen3-VL para páginas individuais). Os resultados aparecem no painel direito de cada documento, como se você usasse **NER** ou **TRIPLET** um por um, e convém revisá-los: são uma proposta do modelo. O fato de o lote mostrar andamento não garante que o serviço esteja disponível nem que cada tarefa termine corretamente.

<a id="corregir-y-resumir-por-lote"></a>
### 14.1. Corrigir o texto ou resumir em lote

**Correção de OCR** e **Resumos** fazem em lote o mesmo que **OCRC** e **OCRR/Resumo** fazem em um documento ([6.2](#capitulo-6-obtener-texto-de-documentos)), página por página.

**Correção de OCR** usa o prompt de correção de **Configurações → Prompts** e o modelo de correção de **Parâmetros do modelo** e substitui o texto de cada página pela versão corrigida. O original fica guardado: no documento, **Texto extraído** sobre o visualizador oferece **Restaurar OCR original** para voltar a ele. Cada página é corrigida uma única vez e as que já estão corrigidas são ignoradas, então repetir o lote não as cobra de novo. Os embeddings, as entidades e as triplas que já existiam ficam como estão: a correção muda o texto e não refaz o que deriva dele até que você peça. Dentro do mesmo lote, as operações feitas pela primeira vez em uma página esperam sua correção e usam o texto corrigido.

**Resumos** escreve um resumo de cada página com o prompt de resumo de **Configurações → Prompts** e o modelo de resumo de **Parâmetros do modelo**. Ele aparece no documento, na seção **Resumo** de **Texto extraído** dessa página, e uma página que já tem resumo é ignorada. Se o mesmo lote também corrige essa página, o resumo espera a correção e resume o texto corrigido.

No Lite, os dois são chamadas pagas ao OpenRouter por página e precisam da chave salva em **Configurações → APIs remotas → OpenRouter**. No Pro, **Resumos** roda localmente com o Gemma conforme o **Modo LLM** (não exige o OpenRouter), enquanto a **Correção de OCR** em lote ainda exige uma chave do OpenRouter habilitada na interface, mesmo quando existe o corretor local para páginas individuais. Convém revisar o resultado: o modelo pode omitir dados ou mudar o sentido, assim como em um documento isolado ([6.2](#capitulo-6-obtener-texto-de-documentos)).


<a id="esquema-propio"></a>
### 14.2. Extrair uma tabela com seu próprio esquema

As entidades e as triplas sempre buscam a mesma coisa. Com um **esquema personalizado** é você quem decide quais dados tirar de cada documento, e o lote monta uma tabela com uma linha para cada caso que encontrar. Por exemplo, para registros de um porto: **navio**, **carga** e **destino**.

1. Em **Laboratório → Lotes**, abaixo das operações, procure **Esquema personalizado** e clique em **Novo esquema**.
2. Dê um nome ao esquema e, se quiser, escolha em **Modelo** um só para este esquema: é uma lista com busca como em [Nova investigação](#capitulo-10-investigacion), com o catálogo do OpenRouter ou com o que o seu servidor próprio publica, conforme o mecanismo ativo. **O modelo geral** usa o de **Parâmetros do modelo**; cada mecanismo guarda sua escolha e trocar de mecanismo a restaura sem apagar a outra. Só é possível escolher um modelo do catálogo; se o servidor próprio publica um só, ele escolhe sozinho. O catálogo do OpenRouter é carregado com a chave salva; sem ela, o campo avisa e oferece **Abrir Configurações**. Adicione um **Campo** para cada dado. Em **O que é (ajuda o modelo)** explique com suas palavras o que o modelo deve procurar, por exemplo «nome da embarcação».
3. Para uma lista de valores simples, marque **Pode se repetir** no campo. Para registrar cada pessoa de uma família, escolha **Grupo**, dê o nome «Pessoas» e marque **Pode se repetir**. Use **Adicionar campo filho** para nome e idade. Você pode aninhar até cinco níveis de grupos, por exemplo para listar os empregos de cada pessoa.
4. Clique em **Salvar esquema**. Ele fica selecionado em **Esquema personalizado**.
5. Antes do lote completo, teste o esquema: selecione uma ou mais coleções e, em **Teste com uma amostra**, escolha o **Tamanho da amostra** (de 1 a 10 documentos) e clique em **Processar amostra aleatória**. Só entram documentos que já têm texto; se nenhum tiver, passe-os primeiro pelo OCR. **Parar** encerra o teste ao terminar o documento em andamento.
6. Compare os resultados com os documentos. Se for preciso, ajuste os campos, os esclarecimentos ou o modelo com **Editar** e salve, ou mude os parâmetros nas Configurações. **Processar esta amostra novamente** usa os mesmos documentos e acrescenta uma coluna ao lado da anterior, com a versão do esquema, o modelo e os parâmetros de cada teste. **Processar amostra aleatória** escolhe outra amostra; as anteriores continuam na lista **Amostra** até você clicar em **Descartar amostra**.
7. Selecione as coleções e clique em **Analisar seleção**. A proposta informa quantos documentos passam pelo esquema. Depois, **Iniciar lote**.
8. Quando terminar, escolha o esquema e clique em **Mostrar resultados**. A tabela mostra uma linha por caso, com o documento de onde ele saiu.

Os resultados dos testes ficam separados: não aparecem em **Mostrar resultados** nem nos downloads, e o lote completo também processa os documentos da amostra. No Lite, cada documento de cada teste é uma consulta paga ao OpenRouter; esse gasto não é somado ao consumo mostrado nos lotes. No Pro, quem decide é o **Modo LLM**: no modo local, o teste roda com o modelo local mesmo que o esquema tenha outro escolhido; para comparar modelos do OpenRouter, escolha o modo OpenRouter. Cada coluna indica o modelo que respondeu. Se um resultado diz que não foi possível ler a resposta, isso não significa que não haja casos: aumente **maxTokens** em **Parâmetros do modelo** ou teste outro modelo.

**Ver registro** mostra cada grupo separadamente. Se a versão do esquema for conhecida, você pode corrigir valores, adicionar ou remover registros filhos e salvar. Enquanto houver correções, o reprocessamento não substitui os resultados desse documento e esquema. Confirme **Restaurar original** apenas se quiser descartar as correções desse registro e remover a proteção.

JSON e JSONL preservam os grupos. **Baixar CSV** gera uma planilha para esquemas simples ou um ZIP com a tabela principal e uma por grupo. Relacione `parent_id` ao `row_id` da tabela superior. `ordinal` indica a posição no grupo.

Um documento que já tem resultados com esse esquema não é processado de novo. **Editar** muda o nome ou os campos para os próximos lotes; os resultados anteriores mantêm os campos com que foram extraídos. **Excluir** elimina o esquema e todos os seus resultados.

O modelo copia o que encontra no texto, mas pode errar ou pular casos, sobretudo se o OCR tiver erros. Revise uma amostra comparando com os documentos antes de usar a tabela. No Lite cada documento é uma consulta paga ao OpenRouter; no Pro, com o **Modo LLM** local, ele é processado no computador. Os esquemas e seus resultados ficam neste computador: ainda não viajam com a sincronização.

<a id="flujos-guardados"></a>
### 14.3. Salvar uma combinação como fluxo

Se você sempre processa suas coleções com os mesmos passos, salve-os uma vez. Marque as operações (e o esquema personalizado, se usar um), clique em **Salvar como fluxo**, digite um nome — por exemplo «Registros do porto» — e **Salvar**. Da próxima vez, escolha-o em **Fluxo salvo** e elas ficam marcadas sozinhas. Um fluxo só lembra o que marcar: as coleções você escolhe em cada lote. Salvar com um nome que já existe o substitui.

---

<a id="capitulo-15-sincronizacion-y-nube"></a>
## Capítulo 15. Sincronização e nuvem

A sincronização é opcional. Se você trabalha em um único computador, pode deixá-la desativada. Ao ativá-la, o EntropIA envia os dados incluídos na sincronização ao seu serviço na nuvem. Revise quais informações são sincronizadas e as condições do serviço antes de entrar.

### 15.1. Entrar e sincronizar

1. Abra **Configurações → Sincronização**.
2. Entre ou escolha **Registrar conta** se ainda não tiver uma. A senha nova deve ter pelo menos 10 caracteres. Depois de se registrar, clique em **Entrar**: o registro não inicia a sincronização.
3. Em **O que você quer sincronizar?**, escolha **Só escritos** (a opção padrão) ou **Tudo**.
4. Use **Sincronizar agora** ou ative **Sincronização automática** e escolha um intervalo em minutos (mínimo 1). Esses controles se aplicam a partir da própria seção, não com o salvamento das APIs.
5. Revise os computadores conectados, o espaço e o seu plano. Você pode revogar outros computadores; para o atual, saia da conta.
6. Para deixar de usar a conta neste computador, use **Sair**. As alterações não sincronizadas não se perdem: elas, e as que você fizer sem sessão, são enviadas quando você entrar de novo com a mesma conta.

**O que é sincronizado.** Há duas opções, que você pode mudar a qualquer momento:

- **Só escritos** (padrão, com qualquer plano): os documentos de Escrita, com suas imagens e citações.
- **Tudo:** além disso, as coleções, as fotos, os arquivos e o resto do banco de dados. Ocupa mais espaço no servidor.

A escolha se aplica a todos os seus computadores: você a faz em um e os demais a adotam na próxima sincronização. Ela fica salva na sua conta, e para mudá-la é preciso ter conexão. Ao escolher **Tudo**, o EntropIA pede confirmação (**Sincronizar tudo**), porque cada computador envia o que tinha ficado sem enviar e baixa o que lhe falta. Os computadores com uma versão do EntropIA anterior a esta opção continuam sincronizando tudo até que você os atualize. Voltar para **Só escritos** não apaga nada do que já está no servidor: fica lá até que você o remova com **Liberar espaço na nuvem** ([15.2](#capitulo-15-sincronizacion-y-nube)).

> **Atenção:** com **Só escritos**, suas fotos e coleções não ficam salvas na nuvem. Para protegê-las, faça [backups](#copias-de-seguridad).

O EntropIA (Lite e Pro) usa o serviço incluído; não é possível mudar o endereço dele nem escolher coleções individuais para sincronizar. Com **Tudo**, o EntropIA também pode pedir sua confirmação se a primeira sincronização ultrapassar 500 MiB (cerca de 525 MB).

### 15.2. Estados, erros e dados

O indicador inferior pode mostrar que a sincronização está em dia, que há atividade, falta de conexão, um erro, diferenças entre computadores ou um aviso relacionado ao horário do dispositivo. Clique nele para abrir a configuração e ler mais detalhes. Se houver diferenças, revise-as antes de supor que os dois computadores têm o mesmo conteúdo.

**Use a mesma versão em todos os computadores.** Quando uma versão nova acrescenta dados que são sincronizados (por exemplo, a 1.5.0 incluiu a frase de cada relação e o contexto das coleções, e a 1.7.0 os aliases), o primeiro computador atualizado que sincroniza eleva o formato da conta; os computadores que ainda não foram atualizados ignoram esses dados novos até que você os atualize. Lite e Pro podem sincronizar com a mesma conta.

**Atualizar conflitos** consulta os avisos de novo; os detalhes podem ser revisados em **Registros**. **Marcar vistos** reconhece o aviso: não permite escolher uma versão nem resolve manualmente a diferença.

**Refazer sincronização completa** baixa de novo o estado completo do servidor, mantendo as alterações locais que ainda não foram enviadas; serve se você precisar reconstruir o estado sincronizado neste computador. **Reverificar arquivos** coloca os arquivos na fila para reenvio a fim de verificá-los; não cria uma cópia de segurança (para isso existem os [backups](#copias-de-seguridad)). **Excluir meus dados do servidor** exige a senha e a confirmação de **Excluir tudo**. Elimina os dados remotos, mas mantém os deste computador. Não use isso como teste para resolver um erro. **Reverificar arquivos** só atua com a opção **Tudo**.

**Liberar espaço na nuvem** aparece só com **Só escritos**. Remove da nuvem as coleções, as fotos e os arquivos; seus escritos ficam. Exige a senha e a confirmação de **Liberar espaço**. Não apaga nada dos seus computadores, mas o que estiver só na nuvem se perde: antes, confira se seus computadores têm tudo de que você precisa. O diálogo avisa se faltam baixar arquivos neste computador ou se ele nunca terminou de baixar sua biblioteca: o que faltar e não estiver em outro computador se perde. Se depois você escolher **Tudo**, seus computadores enviam tudo de novo. O que foi enviado na última hora pode permanecer: repita a operação mais tarde. Antes de liberar espaço, atualize o EntropIA e sincronize em todos os seus computadores.

> **O que viaja e o que não viaja.** Com **Só escritos**, viajam apenas os manuscritos de Escrita, com suas imagens. Com **Tudo**, são sincronizadas as coleções (com o seu [Contexto para a IA](#contexto-ia)), os documentos e seus arquivos, textos, notas, tópicos, anotações, entidades e seus [aliases](#alias-de-entidades), relações (com sua frase de origem), resumos, embeddings e conversas do Chat. Os manuscritos de **Escrita** também são sincronizados, com suas imagens, e podem ser compartilhados com outra conta ([11.8](#compartir-manuscrito)); as investigações concluídas ou com falha viajam com seu relatório ([10.4](#capitulo-10-investigacion)). **Não** são sincronizados o catálogo nem os PDFs da [Biblioteca](#biblioteca) (cada computador os sincroniza a partir do seu Zotero, e suas anotações viajam pelo Zotero), as **Versões anteriores** de transcrições (`transcription_versions`), os assistentes externos pareados e suas pastas de entrada, as conversas do chat de ajuda, o histórico de processos de cada documento, os esquemas personalizados e suas tabelas, os fluxos salvos, as coleções de exemplo, as chaves dos provedores nem as preferências de Aparência. Quando o servidor aceita o canal derivado da Biblioteca, são sincronizados, sim, os resultados pagos de OCR por página e os embeddings derivados dessas obras, para que outro computador da mesma conta não pague por eles de novo ([12.4](#biblioteca)).

![Decidir, entrar, configurar e revisar o estado da sincronização.](images/14-sincronizacion-opcional.svg)

### 15.3. Solicitar outro plano de sincronização

Se você precisar de outra capacidade, abra **Solicitar mudança de plano**, escolha um plano do catálogo disponível, acrescente uma nota opcional e clique em **Enviar solicitação**. **Solicitação em análise** significa que um administrador precisa revisá-la: não é um pagamento nem uma mudança imediata. Os planos de sincronização não dão créditos para o OpenRouter, o AssemblyAI nem o GLM-OCR.

---

<a id="capitulo-16-configuracion-y-herramientas-generales"></a>
## Capítulo 16. Configurações e ferramentas gerais

![Captura das Configurações no Lite recém-instalado: cartões do OpenRouter, do fallback Vercel AI Gateway e do AssemblyAI ainda sem chave salva, e a fileira de abas, incluindo Assistentes e Aparência.](images/EntropIA-Configuracion.webp)

Abra **Configurações** com o botão de engrenagem da barra superior. O Lite tem **13 abas** e o Pro tem **15 abas**, porque acrescenta **Motores** (a aba inicial no Pro) e **Dependências de IA**. Se você sair das Configurações ou pressionar **Esc** com alterações não salvas, aparece um aviso para voltar e salvar ou confirmar com **Descartar alterações**:

| Aba | Para que serve | Recomendação inicial |
|---|---|---|
| **Motores** *(só Pro, inicial)* | Escolher onde cada tarefa roda (**Modo LLM**, **Modo STT**, **Modo OCRH**, **Embeddings BGE-M3**, **Motor OCRL** e **Detecção de layout da página**) ([16.7](#motores-locales-pro)). | No Pro, comece por aqui para decidir o que roda localmente e o que vai para a nuvem. |
| **Modelos locais** | Baixar, acompanhar o andamento e excluir os modelos locais: no Lite, o **Pacote OCRL** e **Recorte de página**; no Pro, também os demais (**Gemma**, **BGE-M3**, **Reranker RAG**, **GLM-OCR**, **PaddleOCR-VL 1.6 GGUF**, **Qwen3-VL**) e o servidor local `llama-server` ([16.7](#motores-locales-pro)). | Baixe só os modelos das tarefas que você for usar localmente. |
| **APIs remotas** | Conectar e ligar ou desligar os serviços que reconhecem texto, transcrevem áudio e ajudam com tarefas de IA. | Configure só os que você for usar; teste a conexão e salve. |
| **Prompts** | Revisar as instruções que o EntropIA segue ao corrigir texto, resumir ou propor nomes e relações. | Mantenha os valores iniciais se não precisar mudá-los. |
| **Parâmetros do modelo** | Ajustar o modelo e a forma como ele prepara cada resposta. | Deixe os valores padrão. |
| **Parâmetros RAG** | Escolher quais passagens dos seus documentos o Chat consulta, quantas usa e quanto da conversa anterior considera. | Deixe os valores padrão até ter uma necessidade concreta. |
| **Agente** | Ajustar os parâmetros do [Agente de investigação](#capitulo-10-investigacion): saída, rede e novas tentativas, arquivo, recuperação e perguntas. | Deixe os valores padrão; eles só mudam as investigações que você criar depois. |
| **Sincronização** | Conectar a conta e compartilhar dados entre computadores. | Não a ative se não precisar usar mais de um computador. |
| **Assistentes** | Permitir que um assistente externo (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou outro assistente MCP) consulte o acervo, conectá-lo com um clique, dar-lhe permissões e escolher suas pastas de entrada ([13.4](#asistentes-externos)). | Deixe-a desligada se você não usa um assistente externo. |
| **Ajuda** | Modelo, contexto, tamanho da resposta, temperatura, histórico, rodadas do agente e respostas locais do chat de ajuda ([13.5](#ayuda-en-la-app)). | Deixe os valores padrão; com o modelo vazio, usa o modelo geral. |
| **Dependências de IA** *(só Pro)* | Preparar o EntropIA Pro com um clique, ativar a GPU NVIDIA, consultar o inventário de modelos/servidores locais e reparar ou reiniciar o ambiente ([16.7](#motores-locales-pro)). | Revise-a se um motor local não responder ou para preparar o computador do zero. |
| **Registros** | Ler mensagens de atividade e de erro. | Anote a mensagem visível antes de compartilhá-la com o suporte. |
| **Backups** | Escolher a pasta e a frequência dos backups e fazer um na hora. | Escolha uma pasta em outro disco e ative um backup automático. |
| **Manutenção** | **Índice de busca → Unir palavras cortadas por hífen no fim da linha** (ativada por padrão) e revisão/reparo de versões de imagens que não correspondem ao seu layout ([16.6](#mantenimiento)). | Use-a se você vir avisos de «outra versão da imagem» em muitos documentos. |
| **Aparência** | Mudar tema, contraste, zoom da interface, tipografia e idioma. | Ajuste a legibilidade antes de começar uma sessão longa. |

No **Pro**, toda a configuração local fica concentrada em três abas: **Motores**, **Modelos locais** e **Dependências de IA** ([16.7](#motores-locales-pro)). O Lite só tem **Modelos locais**: o seu único motor de reconhecimento de texto local é o OCRL.

<a id="laboratorio"></a>
**Laboratório.** **Lotes** e **Aliases** não ficam em Configurações. Abra o **Laboratório** pelo ícone de tubos de ensaio da barra superior, logo depois de **Agente de investigação**:

| Aba | Para que serve | Recomendação inicial |
|---|---|---|
| **Lotes** | Processar várias coleções: OCR, embeddings, entidades, triplas, correção de OCR, resumos e esquemas personalizados; acompanhar também a sincronização da Biblioteca. | Faça primeiro um teste com uma coleção pequena. |
| **Aliases** | Ver, editar e excluir os [aliases de entidades](#alias-de-entidades) e revisar as **Sugestões**. | Aceite só os grupos que você conferiu. |

### 16.1. Configurar provedores

Em **APIs remotas**, cada um dos cinco cartões de provedor (**OpenRouter**, **Alternativa: Vercel AI Gateway**, **AssemblyAI**, **GLM-OCR** e **Zotero**) inclui também o interruptor **Usar esta API**: desligá-lo pausa o uso desse serviço sem apagar a chave salva no chaveiro do sistema, e ligá-lo de novo o reativa imediatamente. No Lite, o cartão **OCR da Biblioteca** escolhe com que se leem as páginas digitalizadas das suas obras do Zotero: **OCRH**, o valor inicial, ou **OCRL** ([12.4](#biblioteca)).

1. Procure o provedor da tarefa de que você precisa e confira se **Usar esta API** está ligado.
2. Cole a chave de acesso em **Chave de API**. Use o controle para mostrá-la ou ocultá-la ao revisá-la.
3. Clique em **Testar conexão**.
4. Quando o teste der certo, clique em **Salvar alterações**.

| Provedor | Funções que o utilizam (no Pro, quando você escolhe o modo remoto ou automático) |
|---|---|
| **GLM-OCR / z.ai** | OCRH de imagens e PDFs compatíveis. |
| **AssemblyAI** | Transcreve áudio e permite ditar com o microfone. O seletor **Identificação de falantes no áudio da coleção** controla a separação das falas no STT; o ditado não usa essa identificação. |
| **OpenRouter** | Correção, resumos, Chat, Investigação, agente de Escrita, entidades, relações, esquemas personalizados, embeddings e busca por significado na Biblioteca. Tem campos separados para **Modelo generativo** e **Modelo de embeddings**. O [chat de ajuda](#ayuda-en-la-app) também usa esta chave. |
| **Servidor compatível com OpenAI (opcional)** | Campo do cartão do OpenRouter. Se você digitar o endereço de um servidor próprio compatível com a API da OpenAI (vLLM, Ollama ou um gateway), a geração remota de texto vai para esse servidor em vez do OpenRouter, com o modelo já configurado e sem chave. |
| **Alternativa: Vercel AI Gateway** | Opcional. Se o OpenRouter não responder, estiver sobrecarregado ou ficar sem crédito, as solicitações de texto vão para o Vercel com o mesmo modelo. |
| **Zotero** | Opcional. Guarda uma chave da Web API do Zotero. Ela é usada pelas [anotações da Biblioteca](#anotaciones-zotero) (que precisam de permissão de escrita na biblioteca pessoal) e por **Copiar para o Zotero** do Navegador, que com ela completa os campos vazios de uma obra que já estava no Zotero. **Não** é necessária para citar, sincronizar nem buscar na Biblioteca, que usam o Zotero deste computador. |

Uma chave válida não garante que o serviço esteja funcionando nem que sua conta permita mais usos naquele momento. Antes de enviar material sensível, verifique como o serviço trata os dados. O EntropIA envia o conteúdo necessário para reconhecer, transcrever ou gerar uma resposta.

**Obter chave de API** abre o site do provedor; a conta e o faturamento são gerenciados lá. Os campos permitem mostrar ou ocultar a chave e indicam quando há uma salva no armazenamento do sistema. Não a inclua em capturas de tela nem em mensagens ao suporte.

**Servidor compatível com OpenAI.** Serve para usar modelos que rodam na sua própria máquina ou em um servidor da sua instituição. Digite o endereço base dele (por exemplo `http://localhost:11434/v1` para o Ollama): enquanto estiver preenchido, a geração remota de texto vai para esse servidor em vez do OpenRouter, sem chave e sem fallback do Vercel, e os erros citam o servidor. Cada campo de modelo mostra então o que esse servidor publica (`GET <base>/v1/models`): sem sugestões, com a lista completa; se ele publica um único modelo, escolhe sozinho; se o modelo salvo já não está, avisa **«{id}» não está no catálogo: é mantido até você escolher outro.** e o mantém; se o servidor não responde, avisa **Não foi possível carregar o catálogo: {error}** e não aceita uma nova seleção, e se não lista nenhum mostra **O servidor não listou nenhum modelo.** O OpenRouter e o servidor próprio guardam uma escolha separada por função: trocar de mecanismo restaura cada uma e nunca apaga a outra. Os embeddings e a reordenação continuam usando o OpenRouter (ou os mecanismos locais do Pro). Esvazie o campo para voltar ao OpenRouter. O Chat de investigação e a Ajuda nunca usam o servidor próprio; Investigar e o agente de Escrita sempre usam o OpenRouter.

Cada campo de modelo é uma lista com busca cujas opções dependem do mecanismo que o atende. Em **Local** (Pro) mostra o modelo local somente leitura: o modelo de texto configurado em **Modelos locais** para geração e o modelo local de correção para OCRC, com **Servido pelo mecanismo local (somente leitura).** Com o OpenRouter, a lista vazia oferece primeiro os sugeridos (`openai/gpt-6-luna`, `anthropic/claude-haiku-5.5`, `google/gemini-2.5-flash-lite`, `z-ai/glm-5.3-flash`, `minimax/minimax-m3.1-flash`) quando disponíveis, e ao digitar busca em todo o catálogo por identificador e nome, até 50 correspondências (**Mais {count}: continue digitando para refinar**). Só é possível escolher um modelo do catálogo. No OpenRouter, mantenha um identificador válido para **Modelo generativo** e outro compatível para **Modelo de embeddings**. Em **Automático** (Pro), o campo mostra o modelo remoto com **Modo automático: o modelo local ({model}) responde primeiro; este campo edita o modelo remoto.** Os valores padrão atuais são **`openai/gpt-6-luna`** como modelo geral, **`google/gemini-2.5-flash-lite`** para a correção de OCR (em **Parâmetros do modelo**), **`baai/bge-m3`** para embeddings e **`cohere/rerank-4-fast`** como *reranker* no Lite (em **Parâmetros RAG**). Um modelo que aparece em uma captura de tela é um exemplo daquela instalação, não uma recomendação nem uma garantia de disponibilidade.

**Fallback do Vercel.** No cartão **Alternativa: Vercel AI Gateway**, o link leva à página de chaves do Vercel. Cole a **Chave do Vercel AI Gateway**, clique em **Salvar** e depois em **Testar conexão**: **Conexão pronta: a Vercel respondeu.** confirma que funciona. O Vercel não atende solicitações até que a conta tenha um cartão de crédito cadastrado; o teste avisa. O fallback cobre correção, resumos, entidades, triplas, esquemas personalizados e o Chat. Não cobre **Investigar**, o **Agente de Escrita**, os embeddings nem a reordenação de passagens, que continuam dependendo do OpenRouter. **Remover** apaga a chave.

**Chave do Zotero.** No cartão **Zotero**, cole a **Chave de API do Zotero** criada em zotero.org e clique em **Verificar chave**: aparecem a conta e as permissões sobre a biblioteca pessoal e os grupos. As alterações feitas pela Web API chegam ao seu Zotero local quando o Zotero sincroniza.

**Remover uma chave.** Ao lado de cada chave salva (OpenRouter, AssemblyAI, GLM-OCR e Zotero) há um botão **Apagar chave de …**. Ele pede confirmação, apaga a chave do armazenamento do sistema e deixa sem configuração as funções que a usam até que você cadastre outra.

**Testar conexão não salva a chave.** Depois de **Salvar alterações**, o campo pode ficar vazio enquanto o estado indica que há uma credencial armazenada; isso não significa que ela foi apagada. Com o campo vazio, o teste pode usar a chave salva. Uma conexão correta também não garante cota nem a disponibilidade de todos os modelos. O teste do GLM-OCR faz uma solicitação real ao provedor sobre uma imagem de teste.

### 16.2. Prompts, Parâmetros do modelo, Parâmetros RAG e Agente

**Prompts** permite revisar ou mudar as instruções. Mantenha o marcador **`{text}`**, que insere o material a processar. **Validar alterações** aponta requisitos que faltam; **Restaurar padrão** recupera o texto inicial. Salve depois de restaurar. Se o salvamento levar você a outra aba, corrija o parâmetro indicado: os ajustes de modelos e de RAG também são validados.

**Parâmetros do modelo** organiza ajustes para tarefas como corrigir texto, resumir ou propor nomes e relações. **Parâmetros RAG** permite escolher quais passagens dos seus documentos o Chat consulta, quantas usa e quanto da conversa anterior mantém. Para o uso habitual, deixe esses controles como estão. Se você os mudar, anote os valores anteriores.

Referência avançada de **Parâmetros do modelo**, por processo (correção de OCR, resumo, NER e triplas):

| Parâmetro | Intervalo ou função |
|---|---|
| `model` | Lista com busca do modelo para esse processo, conforme o mecanismo que o atende; só admite modelos do catálogo. |
| `temperature` | 0–2; regula a variação da resposta, não a exatidão factual. |
| `maxTokens` | 1–16000; limita o tamanho da saída. |
| `topP` / `topK` | 0–1 / 0–1000; ajustam a seleção da saída. |
| `presencePenalty` / `frequencyPenalty` | −2 a 2; penalidades de presença e de frequência. |
| `stopSequences` | Até 4 sequências, uma por linha, que interrompem a saída. |
| **Raciocínio** | Quanto o modelo pensa antes de responder: **Padrão do modelo**, **Desligado**, **Baixo**, **Médio** ou **Alto**. O que ele pensa conta dentro de `maxTokens`, então um modelo que raciocina muito pode devolver uma resposta vazia ou demorar demais. O app pergunta ao servidor se o modelo raciocina: se não, o controle fica desativado; se só liga ou desliga o raciocínio, como muitos modelos do Ollama, oferece **Desligado** e **Ligado**. NER começa em **Desligado**. Vale para o OpenRouter e o servidor próprio, não para o motor local do Pro. |

A ficha **Writing agent** é a do **Agente** da **Escrita** (ortografia, redação, clareza e as demais ações). Tem apenas `model`, `temperature`, `maxTokens` (1024–131072) e **Raciocínio**, porque o agente não usa os outros parâmetros; sempre consulta o OpenRouter, mesmo com um servidor próprio, e não herda o modelo geral. Sua lista é a do OpenRouter (sugeridos primeiro, catálogo completo ao digitar). Começa com `anthropic/claude-sonnet-5.5`, raciocínio **Médio** e 16384 tokens.

Em **Parâmetros RAG**, o modelo de *reranker* reordena as passagens recuperadas e não substitui o modelo que redige a resposta. O modelo do Chat nunca vai para o servidor próprio: em **Local** mostra o modelo local somente leitura e nos demais modos oferece o catálogo do OpenRouter. Mude um ajuste por vez e compare com uma consulta conhecida; os limites do provedor podem ser mais restritivos que os do formulário. O chat também tem **Raciocínio**, o mesmo controle dos Parâmetros do modelo, que começa em **Médio**; o chat só usa o OpenRouter, então é lá que o app verifica se o modelo raciocina.

**Agente** reúne os **Parâmetros do Agente de Investigação**, em cinco grupos:

| Grupo | O que ajusta |
|---|---|
| **Modelo e saída** | O limite de saída, a temperatura e o **Raciocínio** de cada resposta do modelo. O raciocínio começa em **Médio**; se o modelo não raciocina, o seletor fica desativado. |
| **Rede e novas tentativas** | Quanto cada tentativa espera antes de abortar e as esperas entre novas tentativas. |
| **Arquivo** | O tamanho dos lotes e dos fragmentos de texto que o agente lê do corpus, e a janela das citações. |
| **Recuperação** | Quantos candidatos cada busca traz, como eles são fundidos e reordenados e quantos caracteres tem cada fragmento. |
| **Esclarecimento e consultas** | Quantas perguntas ele faz no mínimo antes de montar o plano e quantas consultas prepara por modalidade. |

Cada campo mostra seu valor **Padrão**, e **Restaurar padrões** recupera todos eles. Os valores numéricos usam o controle − / valor / +: os botões − e + sobem ou descem dentro da faixa e o valor também pode ser digitado à mão. Um valor fora do intervalo mostra o motivo e não é salvo. Os parâmetros **ficam congelados ao criar a investigação**: mudá-los aqui não altera as que já existem, só as que você criar depois.

### 16.3. Aparência, idioma e acessibilidade visual

Abra **Configurações → Aparência**. Os ajustes visuais não ficam mais na barra superior. Eles se aplicam ao serem escolhidos; não mudam o conteúdo dos documentos.

- **Tema:** **Escuro**, **Quente**, **Claro**, **Lite**, **Papel**, **Floresta** ou **Vibrante**. **Papel** imita o papel de arquivo e é confortável para ler digitalizações durante horas; **Floresta** é escuro com detalhes verdes; **Vibrante** é o mais chamativo, violeta e fúcsia. Todos mantêm o texto legível nos três níveis de contraste. «Lite» é o nome de um tema visual; não é uma mudança de produto em relação ao Pro.
- **Contraste:** **Contraste suave**, **Contraste normal** ou **Contraste alto**.
- **Zoom:** clique em **+** ou **−**, ou em **Redefinir zoom**. O intervalo é de 75 % a 125 %, em passos de 5 %. No Windows você pode usar **Ctrl +**, **Ctrl −** e **Ctrl 0**.
- **Tipografia:** opções **Acadêmica**, **Moderna**, **Editorial** e **Arquivo**.
- **Idioma:** **Español**, **English**, **Português** ou **Français**. Muda os textos da interface, não o idioma dos seus documentos. Em português e em francês, os rótulos dos passos do assistente de Ajuda e as instruções para conectar assistentes ainda aparecem em inglês; as perguntas frequentes da Ajuda e o manual em que ela pesquisa seguem o idioma escolhido.

A navegação é controlada fora de Aparência:

- **Painel lateral:** em uma única tela e dentro de Coleções, **Ctrl+B** recolhe ou mostra o explorador. Na visualização dividida, o explorador se abre como painel sobre a área ativa; veja [abas e visualização dividida](#pestanas-y-vista-dividida).
- **Abas e visualização dividida:** permitem trabalhar com até quatro percursos e ver dois ao mesmo tempo a partir da barra superior.

### 16.4. Banco de dados, estado e avisos

O botão **Banco de dados** abre o **Navegador do banco de dados**, uma página somente leitura para consultar listas de dados, buscar e ordenar seus itens e baixar uma tabela como JSON ou CSV. Ele não permite recuperar documentos nem salvar um backup completo.

![Captura do Navegador do banco de dados: seletor de tabela, filtro simples, linhas por página, dados, controles de cópia e download em JSON ou CSV.](images/EntropIA-Base.webp)

1. Escolha uma **Tabela** no seletor.
2. Use **Filtro simples** para restringir o que você vê.
3. Clique em um cabeçalho para ordenar e escolha **25, 50 ou 100 Linhas por página**.
4. Use os controles de cópia ou de ampliação para ler uma célula longa; Esc fecha a ampliação.
5. Se você precisar compartilhar dados, escolha **JSON** ou **CSV** e revise o arquivo baixado antes de enviá-lo: ele pode conter texto das suas fontes.

O download respeita o filtro e a ordem e contém **todas as linhas correspondentes, não só a página visível**. Para baixar a tabela inteira, limpe o **Filtro simples** antes de exportar.

Não é preciso usar esta ferramenta para importar, reconhecer texto ou escrever. É uma consulta avançada, não um editor de banco de dados nem um mecanismo de restauração: para isso existem os [backups](#copias-de-seguridad).

A barra inferior também mostra os lotes, a sincronização e, quando for o caso, o sino de notificações. Um aviso de atualização pode oferecer **Ver atualização**, que abre a página da Microsoft Store; ele não instala a atualização.
O rodapé também inclui links para o GitHub e o HLab.

### 16.5. Consultar registros para pedir ajuda

Em **Configurações → Registros**, **Refrescar** (*atualizar*) atualiza a visualização e **Copiar** copia os últimos 20 registros exibidos. **Abrir carpeta** (*abrir pasta*) dá acesso aos arquivos de registro; **Limpiar** (*limpar*) apaga os registros correspondentes. Guarde a mensagem de que você precisa antes de limpar e verifique se ela contém caminhos ou dados sensíveis antes de compartilhá-la.

<a id="mantenimiento"></a>
### 16.6. Manutenção: índice de busca e versões de imagens

**Configurações → Manutenção** reúne duas ferramentas de manutenção do seu acervo:

**Índice de busca → Unir palavras cortadas por hífen no fim da linha.** Ativada por padrão, faz a busca encontrar «trabalhadores» mesmo que o OCR tenha deixado «trabalha-» e «dores» em duas linhas diferentes. Não modifica o texto salvo de nenhum documento; se você mudá-la, o índice de busca é reconstruído automaticamente em segundo plano.

**Revisar versões de imagem.** As versões anteriores à 1.6.0 não registravam de qual arquivo saía o layout de uma imagem, e uma imagem editada podia acabar mostrando uma versão diferente daquela sobre a qual suas caixas foram calculadas:

1. Clique em **Revisar**. O andamento é exibido (**Revisando N de M imagens…**). Nada muda ainda.
2. Leia o **Resultado da revisão**: quantas imagens com layout foram revisadas, quantas correspondem, quantas **Mostram uma versão mais antiga que o seu layout** (reparáveis) e os casos que não são alterados automaticamente (mais de uma versão corresponde, a versão que corresponde é posterior ao layout, nenhuma corresponde ou o arquivo está faltando).
3. Em **Imagens a reparar**, cada linha diz o que é exibido e de qual versão é o layout. Marque as que quiser (**Selecionar tudo** / **Nenhuma**). **Registrar também a origem de N layouts anteriores** registra de qual arquivo saíram os layouts antigos que correspondem sem ambiguidade.
4. Em **Imagens com o layout de outra versão**, aparecem as imagens cujo layout precisa ser revisado ou recalculado à mão (por exemplo, imagens mais novas que o seu layout). Cada linha oferece o botão **Abrir**, que abre essa imagem em uma nova aba diretamente na aba **Layout**.
5. Clique em **Aplicar** e confirme. **Nenhum arquivo é excluído ou modificado**: só muda qual versão é exibida. Ao terminar, **Pronto** informa quantas imagens foram reparadas.

Se o acervo mudou entre a revisão e a aplicação, nada é aplicado e é preciso revisar de novo. Cada reparo fica registrado no [histórico de processos](#historial-de-procesos).

<a id="motores-locales-pro"></a>
### 16.7. Motores, modelos locais e dependências de IA (só Pro)

O EntropIA Pro traz motores de IA que rodam no seu computador e organiza a configuração deles em três abas: **Motores** (aba inicial no Pro), **Modelos locais** e **Dependências de IA**. Na primeira vez que você abre o Pro, ele baixa sua **base de IA** (cerca de 2,2 GB, verificada com assinatura) e depois instala as dependências; um aviso mostra o andamento e permite pausar ou tentar de novo. Os modelos maiores são baixados em **Modelos locais** ou com **Preparar o EntropIA Pro**.

#### Aba Motores

| Ajuste (em **Motores**) | Opções | Notas |
|---|---|---|
| **Modo LLM** | **Local**, **OpenRouter**, **Automático** | O modelo local (Gemma) roda com o llama.cpp, sem conexão. Automático prioriza o local e usa o OpenRouter como fallback. Afeta resumos (incluindo os lotes), relações, esquemas, Chat, ajuda local e a seleção do Qwen3-VL no `OCRC`. |
| **Embeddings BGE-M3** | **API do OpenRouter** ou **ONNX local** | **Pasta do modelo BGE-M3 local** permite apontar para outra pasta com `model.onnx`, `model.onnx_data` e `tokenizer.json`. |
| **Modo STT** | **Local**, **AssemblyAI**, **Automático** | **Motor STT local**: **Parakeet (rápido)** (cerca de 2,5 GB, 25 idiomas; não exige o ambiente Python) ou **Whisper** (exige o Faster Whisper em **Dependências de IA**). **Detectar falantes**: até 4, só com o Parakeet (cerca de 400 MB a mais). |
| **Modo OCRH** | **Local**, **GLM-OCR (z.ai)**, **Automático** | **Motor OCRH local**: **Automático** (GLM-OCR local ou PaddleOCR-VL 1.6 GGUF na GPU, se estiverem instalados; senão, PaddleOCR-VL na CPU), **GLM-OCR local** (~1,4 GB, GPU ≥4 GB de VRAM), **PaddleOCR-VL 1.6 GGUF** (na GPU via `llama-server`) ou **PaddleOCR-VL** (CPU). Muda sem reiniciar. |
| **Motor OCRL** | **PP-DocLayoutV3 + PP-OCRv5 Latin** (padrão) ou **PP-DocLayoutV4 + PP-OCRv6 Tiny** | O primeiro vem com a base de IA do Pro e é o que o Pro já usava: atualizar não muda o seu motor, a não ser que você tivesse escolhido o perfil **Rápido (PP-OCRv6 Tiny)** de versões anteriores: esse perfil não existe mais e, para continuar com o Tiny, é preciso escolher o segundo. O segundo é o do EntropIA Lite, a opção mais rápida: nos testes do projeto levou cerca de metade do tempo e encontrou menos palavras. É baixado uma única vez (67 MiB), na primeira vez que você usa o OCRL depois de escolhê-lo e de o app perguntar, ou em **Modelos locais**. O motor escolhido vale para o botão **OCRL**, os lotes e a Biblioteca. |
| **Detecção de layout da página** | **Limiar de detecção de caixas** (`0,1` a `0,9`; padrão `0,4`) | Usa o `PP-DocLayoutV3` antes de ler, compartilhado pelo OCRL com PP-OCRv5 Latin e pelo OCRH local (GLM-OCR e PaddleOCR-VL) para detectar as mesmas caixas de texto, títulos e imagens. O PP-DocLayoutV4 não usa este limiar. Um valor mais baixo encontra mais caixas (e mais ruído das margens); um mais alto pode perder títulos. Vale a partir da próxima página que você processar. |

#### Aba Modelos locais

Reúne os cartões de download e gerenciamento dos modelos instalados no computador, com estado, barra de progresso, **Baixar modelos**, **Tentar baixar de novo** e botões para liberar espaço (**Excluir modelos** ou **Excluir pacote OCRL**). No Lite mostra só o pacote OCRL e o recorte de página:

- **Modelo local:** arquivo GGUF para Chat, resumos, relações, esquemas e ajuda local. Sem ele, essas funções usam o OpenRouter (se estiver configurado) ou ficam desabilitadas.
- **Embeddings BGE-M3:** download do modelo ONNX local.
- **Reranker RAG local:** `BGE Reranker v2 M3` (cerca de 561 MB) para reordenar as passagens do Chat no computador.
- **GLM-OCR local:** modelos (~1,4 GB) para OCRH de alta precisão na GPU (≥4 GB de VRAM).
- **PaddleOCR-VL 1.6 GGUF:** variante GGUF do PaddleOCR-VL acelerada na GPU por meio do `llama-server`.
- **Corretor local (Qwen3-VL):** modelo de 4B (~2,9 GB, GPU ≥6 GB de VRAM). Com o **Modo LLM** em **Local** ou **Automático**, o `OCRC` o prefere automaticamente quando ele está instalado e há uma GPU compatível, mesmo que você tenha uma chave do OpenRouter salva.
- **Pacote OCRL (PP-DocLayoutV4 + PP-OCRv6 Tiny):** o motor OCRL do Lite (67 MiB); no Pro só é necessário se você o escolher em **Motor OCRL**. Você pode removê-lo quando quiser com **Excluir pacote OCRL**.

**Servidor local (`llama-server`).** O GLM-OCR local, o **PaddleOCR-VL 1.6 GGUF**, o corretor **Qwen3-VL** e o **Gemma 4 na GPU** (para o Chat interativo e a ajuda local) compartilham o servidor local `llama-server`. O aplicativo detecta sua placa de vídeo e, com **Baixar llama-server**, baixa a compilação correspondente: **CUDA** no Windows com GPU NVIDIA (~656 MB), **Vulkan** no Windows com GPU AMD ou Intel (~33 MB), **ROCm/HIP** no Linux com GPU AMD ou Intel (~244 MB, com fallback **Vulkan** de ~32 MB) e **Metal** no macOS com Apple Silicon (~12 MB). No Linux Pro (`.deb`), a compilação CUDA do `llama-server` já vem incluída no instalador. São necessários pelo menos 4 GB de memória de vídeo para o OCRH na GPU e 6 GB para o Qwen3-VL ou a IA de texto na GPU; o cartão avisa quando a placa não é suficiente. Sem uma GPU compatível, o cartão indica que nada é baixado e que convém usar o PaddleOCR-VL na CPU e a correção pelo OpenRouter. Os modelos e o servidor ficam nas pastas do aplicativo e não entram nos backups: são baixados de novo.

#### Aba Dependências de IA

- **Preparar o EntropIA Pro:** botão de um clique que instala o runtime base, as dependências de Python e todos os modelos locais elegíveis para o seu computador. Baixa **um arquivo por vez**, verifica antes o espaço livre em disco e permite retomar ou tentar de novo se a conexão for interrompida.
- **Seu computador tem uma GPU NVIDIA → Usar a GPU:** quando detecta uma GPU NVIDIA com pelo menos 8 GB de VRAM e driver atualizado (≥576 no Windows ou ≥575 no Linux), oferece este interruptor para baixar e ativar o pacote CUDA do runtime local.
- **Modelos e servidores locais:** inventário resumido com o estado de cada runtime, servidor e modelo disponível no computador.
- **Base de IA e componentes do Python:** lista o estado do Python, do PaddleOCR, do Faster Whisper (só necessário se você escolher o Whisper como motor STT), do spaCy e do seu modelo de espanhol, com **Instalar** por componente ou todos juntos. Se a base de IA não pôde ser preparada, explica o motivo (sem conexão, versão sem base publicada, fonte não confiável) e oferece **Reparar runtime**. **Confirmar redefinição do ambiente** apaga o ambiente local para reinstalá-lo do zero. Um selo na aba avisa quando algo precisa de atenção.

Um assistente externo ou o chat de ajuda com permissão de edição podem consultar esse estado e iniciar downloads de qualquer um dos 9 componentes locais (incluindo `paddle_vl`, `parakeet` e `llama_server`) com a ferramenta MCP `models_setup`; não gera custos, mas baixa vários GB.

---

<a id="capitulo-17-exportar-y-descargar"></a>
## Capítulo 17. Exportar, baixar e fazer backup

Escolha o formato conforme o que você quer guardar. Os botões de exportação não são equivalentes e nem todos incluem os arquivos originais. Para guardar **tudo** — banco de dados e arquivos — use os [backups](#copias-de-seguridad).

| De onde | Ação/formato | O que guardar ou levar em conta |
|---|---|---|
| Coleção | **Baixar o texto da coleção**: TXT, Markdown, PDF, Word ou CSV. | Todo o texto extraído da coleção em um arquivo, documento por documento, marcando o texto nativo. |
| Coleção | **Exportar para o EntropIA Web** | Envia a coleção diretamente para a sua conta. |
| Coleção | **Baixar arquivo para o EntropIA Web** | Salve o arquivo e envie-o ao EntropIA Web. Você pode incluir imagens e PDFs, mas não áudios. Não serve para reconstruir a coleção. |
| Documento → **Texto extraído sobre o visualizador**, em PDF/imagens | **Copiar** e **Baixar** como Markdown, PDF ou Word (`.docx`). | Texto do OCR da página selecionada. A transcrição de áudio não tem esse menu; copie o campo editável dela manualmente. |
| Chat de investigação | Baixar a conversa como PDF a partir do histórico. | Salva em Downloads as perguntas, respostas e títulos das fontes, não os arquivos originais. |
| Investigação | Baixar como Markdown, HTML ou Word (`.docx`). | Guarda o relatório e as fontes disponíveis; não há opção de PDF nessa tela. |
| Escrita | **Baixar** como Markdown, HTML ou Word (`.docx`). | Guarda o manuscrito atual; a Escrita não oferece download em PDF. |
| Escrita → Exportar | Escolher como as citações aparecem e ativar **Incluir a bibliografia**. | São preferências de download, não um botão para baixar. A bibliografia inclui as obras do Zotero citadas. |
| Análise de texto da coleção | Baixar o gráfico como PNG. | Guarda o gráfico de frequências, não os documentos originais. |
| Relações 3D | **Salvar o grafo para o Gephi (.gexf)** | A rede visível (nomes e relações) no formato GEXF, para o Gephi ou outras ferramentas de redes. |
| Documento → **Metadados** | **Exportar JSON** do histórico de processos. | Cada processo do documento, com ferramenta, modelo, versões e impressões digitais. |
| Navegador do banco de dados | Baixar JSON ou CSV. | Inclui todas as linhas que atendem ao filtro, na ordem escolhida; não só a página visível nem um backup completo. |
| Lotes → Esquema personalizado | **Baixar CSV** a partir de **Mostrar resultados**. | Uma linha por caso extraído, com seu documento; os valores repetidos vêm separados por ponto e vírgula. |
| Configurações → Backups | **Fazer backup agora** ou backup automático. | Pasta com o banco de dados e todos os arquivos do EntropIA. É a única opção que permite recuperar tudo. |

### 17.1. Preferências de citação na Escrita

Em **Escrita → Exportar**, escolha como aparecem as citações das passagens que você inseriu a partir dos seus documentos:

- **Nota de rodapé**.
- **Referência curta**.
- **Comentário**.
- **Texto citado e nota**.

Em todos os formatos de download (**Markdown**, **HTML** e **Word**), cada citação do corpus inclui o nome da coleção e, no final do arquivo (depois da bibliografia, se você deixar ativada **Incluir a bibliografia** para as obras do Zotero citadas), é acrescentada a seção **Fontes citadas** com os documentos do corpus citados (título, coleção e páginas). O Markdown não aceita comentários; o EntropIA os converte em notas de rodapé e avisa você. Se o Word não puder manter um elemento do formato escolhido, o download para e explica o que seria perdido.

### 17.2. Diferença entre exportar e fazer backup

O arquivo JSON da coleção, o texto da coleção, o CSV de uma tabela, o GEXF de uma rede e os documentos baixados não guardam todos os arquivos e dados necessários para recuperar o EntropIA: servem para ler ou compartilhar resultados. Para poder recuperar o trabalho completo, use os [backups](#copias-de-seguridad). A sincronização na nuvem também não substitui esse backup: se você apagar algo, a exclusão também é sincronizada.

O JSON da coleção pode incluir notas, tópicos, texto de OCR e transcrições, metadados, anotações, layout, entidades, relações e resultados de IA. Os caminhos ou referências aos arquivos não são os PDFs, imagens nem áudios. Revise o conteúdo dele antes de compartilhá-lo: pode conter informações sensíveis do corpus.

<a id="copias-de-seguridad"></a>
### 17.3. Backups

Um backup guarda o banco de dados e todos os arquivos do EntropIA (PDFs, imagens, áudios, imagens dos manuscritos, investigações) em uma pasta nova chamada `entropia-backup-<fecha y hora>`. Ele é configurado em **Configurações → Backups**:

1. Em **Pasta de backup**, clique em **Escolher pasta**. Convém que ela fique em outro disco, em um pendrive ou em uma pasta da qual sua organização faça backup. Ela não pode ficar dentro da pasta de dados do EntropIA.
2. Em **Backup automático**, escolha **Nunca**, **Todos os dias** ou **Uma vez por semana**.
3. Em **Backups a manter**, indique quantos guardar (entre 1 e 100; 5 por padrão). Os mais antigos são apagados automaticamente.
4. Para fazer um na hora, clique em **Fazer backup agora**. Ao terminar, aparece **Backup salvo em** com o caminho; **Último backup** indica a data do mais recente.

Os backups automáticos são feitos enquanto o EntropIA está aberto: o aplicativo verifica a cada hora se é o momento de fazer um. Se a pasta não estiver disponível — por exemplo, um disco desconectado —, o backup falha e é tentado de novo na próxima verificação. Um backup interrompido não conta como backup: ele é descartado.

**O que não inclui.** As chaves dos provedores e a sessão de sincronização, que ficam no armazenamento de credenciais do sistema; seus arquivos originais fora do EntropIA; e, no Pro, os modelos de IA, que são baixados de novo.

**Recuperar um backup.** Não há um botão de restauração: a cópia é feita de volta à mão.

1. Feche o EntropIA.
2. Abra a pasta de dados: no Windows, `%APPDATA%\com.entropia.shared`; no macOS, `~/Library/Application Support/com.entropia.shared`; no Linux, `~/.local/share/com.entropia.shared`. Com as versões da Microsoft Store, se você não a encontrar ali, procure em `%LOCALAPPDATA%\Packages\CONICET.EntropIALite_…\LocalCache\Roaming\com.entropia.shared` (ou `CONICET.EntropIAPro_…` no Pro): o Windows guarda ali os dados dos aplicativos da Store.
3. Mova o conteúdo atual dela para outro lugar, caso você precise dele.
4. Copie para dentro dela todo o conteúdo da pasta `entropia-backup-…` escolhida.
5. Abra o EntropIA e confira suas coleções. Cadastre as chaves de novo se você mudou de computador.

Se você usa a sincronização, ao abrir o EntropIA de novo o backup recuperado é sincronizado com a sua conta. Peça ajuda antes de recuperar um backup antigo em um computador sincronizado.

---

<a id="capitulo-18-ejemplos-paso-a-paso"></a>
## Capítulo 18. Exemplos passo a passo

### 18.1. Tenho um PDF digitalizado e quero buscar no seu conteúdo

![Caso: PDF digitalizado, OCRH, revisão e busca.](images/07-caso-pdf-escaneado.svg)

1. Crie ou escolha uma coleção e clique em **Importar documento**.
2. Abra o PDF e escolha a primeira página.
3. Em **Texto**, execute o **OCRL** ou o **OCRH**. O OCRL roda no seu computador; o OCRH precisa do GLM-OCR configurado e de conexão no Lite, e no Pro pode ser local.
4. Compare o texto com a imagem; corrija nomes ou números lidos errado. Se faltar um parágrafo inteiro ou o final de um, abra **Layout** e [corrija essa caixa](#corregir-cajas) em vez de digitá-lo à mão.
5. Pesquise uma palavra em **Busca** ou na barra superior. Se ela não aparecer, use **Análise → INDEX** e repita a busca.

### 18.2. Tenho fotografias de documentos de arquivo

![Caso: organizar e importar fotografias de arquivo.](images/08-caso-fotografias.svg)

1. Guarde os originais e use nomes que indiquem fundo, data ou número da peça.
2. Importe as imagens para a coleção. Cada foto será um documento separado.
3. Abra cada foto; se for preciso, oriente ou recorte uma cópia para facilitar a leitura.
4. Em **Texto**, execute o OCRH sobre PNG/JPG, revise o resultado e acrescente um tópico ou uma nota de procedência.
5. Use a busca para localizar palavras e abra cada ocorrência na imagem original.

### 18.3. Quero encontrar um tema em muitos documentos

![Caso: preparar textos e localizar termos em vários documentos.](images/09-caso-buscar-tema.svg)

1. Reúna as fontes de trabalho em uma ou mais coleções.
2. Obtenha o texto que faltar e corrija os erros que afetem a busca.
3. Pesquise termos concretos pela barra superior ou por **Busca**; confira cada resultado e sua coleção.
4. Para fazer perguntas sobre as fontes, configure o OpenRouter e abra o **Chat de investigação**. Para um relatório com alcance por coleções, use **Investigar com o Agente** ou **Agente de investigação** na barra superior. Revise a pergunta, escolha coleções com fragmentos, clique em **Investigar** e complete os esclarecimentos e a aprovação do plano.
5. Salve as passagens relevantes como notas com referência à fonte.

### 18.4. Quero resumir e analisar vários documentos

![Caso: preparar o texto, analisar cada fonte e registrar achados.](images/10-caso-analisis-documentos.svg)

1. Importe as fontes e obtenha o texto de cada documento que precisar.
2. Abra cada documento e selecione a página ou o arquivo com texto. Use **OCRR/Resumo** para resumi-lo, **NER** para propor nomes de pessoas ou lugares ou **TRIPLET** para sugerir relações, como quem fez o quê. Para muitos documentos, **Entidades**, **Triplas**, **Correção de OCR** e **Resumos** também rodam em lote: os resumos ficam página por página, não como um resumo geral da coleção. Revise o alcance da saída.
3. Compare cada saída com o texto original; use **Análise de texto** na coleção para observar frequências de palavras e **Frases** para expressões recorrentes.
4. Registre coincidências e diferenças em notas, citando qual documento as sustenta.

### 18.5. Quero redigir um texto acadêmico a partir dos meus documentos

![Caso: criar manuscrito, consultar fontes, citar e exportar.](images/11-caso-escritura-academica.svg)

1. Prepare o texto das fontes. Em **Escrita**, crie um **Novo documento**, digite o título e confirme.
2. Posicione o cursor, abra **Corpus**, pesquise e abra um resultado, escolha arquivo/página e selecione a passagem. Clique em **Inserir como citação**.
3. Se você usa o Zotero, abra-o com a comunicação local habilitada. Na aba **Zotero** do manuscrito, encontre a obra, clique em **Citar** e complete **Ajustar a citação → Pronto**.
4. Redija o argumento e confira citações, páginas e bibliografia. Opcionalmente, selecione um parágrafo e use **Agente → Clareza**; essa assistência exige o OpenRouter e Internet.
5. Em **Exportar**, configure **Citações do corpus** e **Incluir a bibliografia**. Depois, use **Baixar** na barra do manuscrito, escolha Markdown, HTML ou Word e o local. Revise o arquivo e qualquer aviso de exportação.

### 18.6. Quero fazer anotações e usá-las mais tarde ao escrever

![Caso: anotar a fonte e recuperar a nota na Escrita.](images/12-caso-notas-escritura.svg)

1. Abra o documento ou a página e crie uma nota em **Notas**; acrescente um tópico se ajudar a classificá-la.
2. Abra a **Escrita**, crie ou abra um manuscrito e posicione o cursor. No painel, escolha **Notas**, pesquise palavras da nota ou o título do documento de origem e abra o resultado.
3. Escolha **Inserir como texto** para copiar o conteúdo dela ou **Inserir como link** para manter um link.
4. Incorpore a nota ao rascunho e volte à fonte antes de transformá-la em uma citação ou afirmação.

O link guarda um instantâneo e permite consultar a nota de novo; ele não atualiza automaticamente o texto do manuscrito.

### 18.7. Tenho uma entrevista e quero transcrevê-la

1. Guarde o áudio original e confirme que você tem autorização para enviá-lo ao serviço de transcrição.
2. No Lite, configure o **AssemblyAI** em **APIs remotas**, teste a conexão e salve, e escolha se você precisa identificar as falas de cada falante. No Pro, você pode escolher **Modo STT → Local** em **Configurações → Motores** para que o áudio não saia do computador (e **Detectar falantes**).
3. Importe o áudio para uma coleção, abra-o e ouça um trecho para conferir o arquivo.
4. Em **Texto**, clique em **STT** e espere o resultado. Importar ou reproduzir não inicia a transcrição.
5. Ouça de novo as passagens que você vai citar; corrija nomes, datas e atribuições. Se houver rótulos de falantes, use **Renomear falantes**. Anote em uma nota os trechos duvidosos.
6. Selecione e copie a transcrição do campo editável para um arquivo seu. Não há menu **Baixar** para áudio; guarde também o original.

### 18.8. Quero conferir um relatório antes de usá-lo

1. Em **Investigar**, defina uma pergunta delimitada e selecione as coleções pertinentes.
2. Responda aos esclarecimentos e revise as buscas propostas antes de aprová-las.
3. Quando o relatório aparecer, leia a tabela de cobertura: distinga materiais com fragmentos de materiais não processados.
4. Abra uma citação `[n]`, leia a passagem e use **Abrir o documento** para compará-la com a fonte.
5. Revise especialmente as afirmações gerais: nem a quantidade de documentos importados nem a presença de uma citação garantem que toda a evidência esteja coberta.
6. Exporte o relatório revisado. Para desenvolver um manuscrito, trabalhe na **Escrita** e confira as citações ali; não confunda o download do relatório com o salvamento de um manuscrito.

### 18.9. Quero trazer um livro digitalizado do Internet Archive

1. Abra a coleção de destino e clique em **Importar do Internet Archive** (ou **Início → Importar → Do Internet Archive**).
2. Em **Buscar**, digite o título ou o autor e clique em **Buscar no arquivo**. Se você já tiver o endereço, use **Link**.
3. Clique em **Ver arquivos**, marque o PDF que interessa — o **original** costuma ser a digitalização completa — e clique em **Continuar**.
4. Confirme o **Destino**, clique em **Preparar importação**, revise duplicados e tamanho e clique em **Iniciar importação**.
5. Quando terminar, abra o documento e processe uma página com **OCRH** antes de lançar um lote para o livro inteiro.

### 18.10. Quero buscar um tema na minha biblioteca do Zotero e citar a página

1. Abra o Zotero. Em **Escrita → Zotero**, escolha a biblioteca e clique em **Sincronizar biblioteca**. Espere o andamento terminar ou, pelo menos, avançar bastante.
2. Com um manuscrito aberto, passe para a aba **Obras** e pesquise o tema em **Consulta**.
3. Em **Passagens**, use **Abrir passagem** para ler o fragmento no contexto e conferir a página.
4. Posicione o cursor e clique em **Citar passagem**: a citação do Zotero é inserida com essa página. Revise-a em **Ajustar a citação**.
5. Para fazer perguntas sobre essas obras, abra o **Chat de investigação** com **Buscar em → Biblioteca** ou **Ambos**.

### 18.11. Algo falhou e não sei o que fazer

1. Anote o que você estava fazendo e a mensagem que viu.
2. Clique no balão de **ajuda** da barra inferior.
3. Marque **Diagnóstico** e, se quiser, clique em **Ver entrada** para revisar o texto exato.
4. Escreva o que aconteceu, por exemplo «A transcrição de uma entrevista falhou», e clique em **Enviar**.
5. Siga os passos da resposta e abra **Fontes e passos** para ver de qual seção do manual eles saíram. Se a ajuda propuser fazer algo por você, revise o quadro **A Ajuda pede aprovação** antes de clicar em **Aprovar**.

### 18.12. Quero que o Claude Code (ou outro assistente) trabalhe com o meu acervo

1. Instale o assistente no seu computador e confira se ele funciona por conta própria.
2. No EntropIA, abra **Configurações → Assistentes** e ative **Permitir asistentes externos** (*permitir assistentes externos*).
3. Em **Conectar un asistente**, clique no botão do seu assistente (por exemplo **Claude Code**). Se ele não estiver na lista, digite o nome dele, use **Copiar instrução de configuração para qualquer assistente** e cole-a no chat dele.
4. Reinicie o assistente e peça a ele «Mostre o estado do EntropIA»: ele deve responder com a versão e a quantidade de coleções.
5. Se você quiser que ele também prepare lotes, marque **Preparar procesamiento y editar el corpus** (*preparar processamento e editar o corpus*) abaixo do nome dele; para que ele possa pedir processamento pago, **Pedir procesamiento pago** (*pedir processamento pago*). Cada gasto, importação, substituição de texto ou exclusão será aprovado por você em um quadro do EntropIA.
6. Quando não for mais usá-lo, clique em **Revogar**.

---

<a id="capitulo-19-que-hago-si"></a>
## Capítulo 19. O que faço se…?

![Passos gerais: verificar o arquivo, a conexão, a configuração e o erro.](images/13-si-no-funciona.svg)

| Problema | O que verificar |
|---|---|
| Nenhum texto aparece depois de importar | A importação não reconhece texto automaticamente (só salva o texto nativo dos PDFs digitais). Abra **Texto** e use **OCRH** para uma imagem ou PDF compatível, ou **STT** para passar o áudio para texto. |
| O reconhecimento de texto produziu erros | Compare o resultado com a imagem e corrija o que for necessário. Para fotos, use PNG/JPG e confira se a imagem não está borrada, inclinada ou escura. |
| O OCRH não está disponível ou dá erro | No Lite, o OCRH precisa de Internet; o **OCRL** não. Verifique o GLM-OCR em **Configurações → APIs remotas**, teste a conexão e salve as alterações. No Pro, verifique o **Modo OCRH** em **Configurações → Motores** e o motor local escolhido. |
| Não encontro um documento | Abra a coleção certa, limpe os filtros e procure pelo nome em **Pesquisar documentos...** ou use a busca superior. |
| Uma busca não retorna resultados | Confira se o texto da página certa foi reconhecido. Em **Análise**, clique em **INDEX** para prepará-lo e tente uma palavra mais curta ou escrita de outra forma. |
| **Páginas semelhantes** não mostra resultados | Confira se a página ou o arquivo tem texto e se o **EMBED** terminou. No Lite, verifique a conexão com o OpenRouter; no Pro, o motor de embeddings escolhido. |
| Uma operação de IA falha | Verifique a conexão e a chave de acesso do serviço correspondente. Leia a mensagem antes de repetir a operação. |
| Não há modelo disponível | No Lite, verifique qual modelo está selecionado no OpenRouter e se ele está disponível para a sua conta. No Pro, verifique também o **Modo LLM** em **Configurações → Motores** e se o modelo local foi baixado em **Modelos locais**. |
| Não consigo processar um arquivo | Confirme que o arquivo pode ser aberto e está em um formato aceito. Para reconhecer texto, tente uma cópia em PNG/JPG ou um PDF compatível. |
| Um lote mostra um erro | Abra **Laboratório → Lotes**, expanda a tarefa e leia a mensagem. Corrija primeiro o problema e depois tente de novo. |
| Não consigo sincronizar | Verifique o estado na barra inferior, a conexão e a sessão. Em **Configurações → Sincronização** e **Registros** você pode ler mais detalhes; não apague dados como teste. |
| O Zotero não aparece em Escrita | Abra o Zotero e habilite **Permitir que outros aplicativos se comuniquem com o Zotero** em **Editar → Configurações → Avançado**. Depois, volte a **Escrita → Zotero** e use **Atualizar**, se estiver disponível. |
| As anotações da Biblioteca não chegam ao Zotero | Leia o aviso do painel **Anotações**. É preciso uma chave da Web API com permissão de escrita na biblioteca pessoal (**Configurações → APIs remotas → Zotero → Verificar chave**), da mesma conta que você tem aberta no Zotero; nos grupos não é possível anotar. Sem conexão, elas ficam **Pendente**; clique em **Sincronizar com o Zotero** quando a conexão voltar. Veja [12.7](#anotaciones-zotero). |
| Um assistente externo não se conecta | O EntropIA precisa estar aberto e **Configurações → Assistentes → Permitir asistentes externos**, ativado. Teste o conector com `--check`. Se você o revogou, conecte-o de novo (com o botão de um clique ou substituindo a entrada dele pela linha nova, sem adicionar outra). A tabela de [13.4](#asistentes-externos) explica cada mensagem do conector. No Windows, um antivírus pode atrasar a inicialização do conector. |
| Falta ao OCR um parágrafo ou o final de um bloco | Em **Layout**, selecione esse bloco e use **Corrigir caixa**: estique a caixa ou desenhe uma nova e clique em **Reconhecer texto da caixa** ([5.5](#corregir-cajas)). Não é preciso repetir o OCR da página inteira. |
| A investigação parou por um erro | Leia a mensagem exibida e clique em **Tentar novamente** quando o problema estiver resolvido, por exemplo a chave ou o crédito do OpenRouter ([10.2](#capitulo-10-investigacion)). |
| Quero saber o que foi feito com um documento | Abra **Metadados → Histórico de processos**: ele mostra cada processo com sua ferramenta, modelo e versões, e pode ser exportado em JSON ([5.5](#historial-de-procesos)). |
| A Escrita não salvou uma alteração | Espere o estado **Salvo**. Se aparecer **Falha ao salvar**, clique em **Tentar novamente**, se estiver disponível, e copie o texto importante antes de fechar. |
| Quero voltar a uma versão anterior de um manuscrito | Clique em **Histórico de versões** na barra do manuscrito, escolha a versão e **Restaurar esta versão** (ou **Restaurar só esta seção**). O que você tinha fica salvo como outra versão. Veja [11.3](#historial-de-versiones). |
| Não consigo abrir outra aba | O máximo é 4. Feche uma com **Fechar a aba** e clique de novo em **Abrir nova aba**. |
| Não vejo o explorador na visualização dividida | Ele não fica fixo à esquerda. No painel ativo, clique em **Abrir o explorador de documentos**. Esc o fecha. |
| A Escrita aparece em outra aba | Ela só pode estar aberta em uma. Escolha essa aba ou clique em **Ir para essa aba**. |
| **Início → Escrever** não criou outro manuscrito | Se o manuscrito aberto continua vazio e com o título padrão, esse atalho o reutiliza. Para criar outro, use **Novo documento** na lista da Escrita. |
| Não encontro os controles de tema, idioma ou zoom | Eles estão em **Configurações → Aparência**. O zoom do visualizador de uma imagem é independente do zoom da interface. |
| O Início mostra muitos documentos, mas pouco texto processado | Importar não gera OCR/STT. Verifique o **Estado do corpus**, processe uma amostra e depois use lotes para o material compatível. |
| Cliquei em Recuperar e o Chat abriu | **Recuperar** inicia uma consulta nova sobre o corpus; não recupera um backup nem arquivos excluídos. |
| A investigação não cobre todas as minhas fontes | Verifique o escopo e a tabela de cobertura do relatório. Um documento sem fragmentos não fornece evidência textual; processe-o antes de repetir a investigação. |
| A imagem do manual aparece pequena | Clique nela para abri-la em tamanho completo em outra aba. O texto de cada capítulo também explica os passos sem depender da captura. |
| A visualização dividida está desabilitada ou um lado desapareceu | Aumente a janela. Cada painel precisa de pelo menos 640 pixels (uns 1290 no total); com pouca largura, só a aba ativa é exibida. |
| Não encontro Baixar em uma transcrição | Esse menu só existe para o OCR de imagens/PDF em **Texto extraído**, sobre o visualizador. Copie manualmente o campo de transcrição. |
| O OCRC mudou meu texto sem me perguntar | Ele aplica a correção ao terminar. Revise-a e, se necessário, use **Texto extraído → Restaurar OCR original**, guardando antes as alterações manuais. |
| Uma busca retorna outra grafia | Ela pode incluir variantes aproximadas. Abra o documento e confira o termo; isso não é prova de equivalência semântica. |
| Eu me registrei na nuvem, mas não sincroniza | Depois de **Registrar conta**, você precisa clicar em **Entrar**. |
| Salvar alterações falha depois de colar uma chave | Verifique a mensagem e a aba indicada; Prompts, Parâmetros do modelo e Parâmetros RAG também são validados. |
| **Analisar seleção** está desabilitado em Lotes | Escolha pelo menos uma coleção e uma operação. No Lite, se você marcou Embeddings, Entidades, Triplas, Correção de OCR, Resumos ou um esquema, primeiro salve a chave do OpenRouter (no Pro, ela só é exigida para operações em modo remoto e para a **Correção de OCR** em lote). |
| A lista de modelos está vazia ou pede para ir a Configurações | A lista é carregada com a chave do OpenRouter salva. Cadastre-a em **Configurações → APIs remotas** e abra a tela de novo. |
| O OpenRouter ficou sem crédito ou não responde | Verifique sua conta do OpenRouter. Se você configurou o respaldo do **Vercel AI Gateway**, a correção, os resumos, as entidades, as triplas, os esquemas e o Chat continuam pelo Vercel; Investigar, o Agente de Escrita e os embeddings, não. |
| Um PDF do Internet Archive diz que é restrito, criptografado ou privado | O Internet Archive não permite baixá-lo. Procure outra edição ou um arquivo derivado que esteja disponível. |
| Uma importação do Internet Archive foi interrompida | Abra de novo o diálogo do Internet Archive e use **Importações em andamento → Retomar importação** (ou, para uma fila de uma busca inteira, **Continuar a fila**). |
| A Biblioteca está vazia | Você ainda não sincronizou nenhuma biblioteca. Abra o Zotero e, em **Escrita → Zotero**, clique em **Sincronizar biblioteca**. |
| A sincronização da Biblioteca está pausada ou em espera | **Pausado:** o Zotero não responde ou a comunicação local dele está desligada; o EntropIA tenta de novo sozinho. **Em espera:** falta configurar o OpenRouter ou o GLM-OCR, ou baixar o pacote OCRL; a mensagem indica qual. |
| O Chat diz que não buscou na Biblioteca | Não há bibliotecas escolhidas sincronizadas, a indexação não terminou ou não foi possível calcular a consulta com o provedor de embeddings. Leia o aviso e verifique **Configurações → APIs remotas → OpenRouter**. |
| **Relações 3D** não mostra nada | A coleção ainda não tem triplas. Extraia-as com **TRIPLET** ou com um lote de **Triplas**. |
| O backup falha | Confira se a pasta escolhida existe e tem espaço (por exemplo, se o disco está conectado). Se houver outro backup em andamento, espere ele terminar. |
| Ao fechar aparece **Otimizando o arquivo…** | O EntropIA recupera espaço em disco da sua base. Não desligue o computador: a janela se fecha sozinha ao terminar. |
| Não sei como fazer algo e não encontro no manual | Abra a [ajuda](#ayuda-en-la-app) com a bolha da barra inferior e pergunte a ela. Para um erro, marque **Diagnóstico**. |
| A ajuda só responde perguntas frequentes | Falta a chave do OpenRouter ou a conta não tem crédito. Cadastre-a em **Configurações → APIs remotas → OpenRouter** ([13.5](#ayuda-en-la-app)). |
| O botão do seu assistente em **Conectar un asistente** (por exemplo **Claude Code**) diz que não o encontra ou não responde | Use **ou copie o comando** e cole a linha à mão, ou **Copiar instrução de configuração para qualquer assistente**. Confira a conexão com `--check` ([13.4](#asistentes-externos)). |
| Meu assistente não é Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot nem Cursor | Use **Copiar instrução de configuração para qualquer assistente** e cole-a no chat dele ([13.4](#asistentes-externos)). |
| Um aviso diz que o layout ou o texto correspondem a **outra versão da imagem** | Clique em **Executar o layout novamente** ou **Executar o OCR novamente**, ou escolha a versão certa em **Metadados → Versões da imagem**. Para muitos documentos, use **Configurações → Manutenção** ([16.6](#mantenimiento)). |
| Ao refazer o OCR ou transcrever de novo, o EntropIA pergunta se deve continuar | No OCR, a página tem correções feitas à mão que serão substituídas; no áudio, **Transcrever novamente** sempre pede confirmação quando já existe uma transcrição (guardando até 10 **Versões anteriores** locais). Cancele se não quiser substituí-la. Os lotes nunca sobrescrevem um texto corrigido à mão. |
| Um nome aparece escrito de várias formas nas entidades ou no grafo | Unifique-as com **Igual a…** ou em **Laboratório → Aliases** ([8.2](#alias-de-entidades)). |
| Um PDF digital já tem texto sem ter passado por OCR | É o texto nativo dele, salvo ao importar. Se estiver quebrado ou ilegível, clique em **OCRH** para reconhecer a página. |
| O lote de OCR pula páginas de PDF | São páginas com texto nativo. Marque **Incluir texto nativo** se quiser reconhecê-las mesmo assim. |
| **Relações 3D** diz que oculta nomes | Um máximo ou um limiar de **Configurações → Relações 3D** os deixa de fora. Reduza os limiares ou use **Adicionar todas as suas relações ao grafo** em um nome. |
| (Pro) Um motor local não funciona ou diz que faltam modelos | Verifique o modo escolhido em **Configurações → Motores**, o cartão do modelo em **Configurações → Modelos locais** (**Baixar modelos**) e a aba **Dependências de IA** (**Preparar o EntropIA Pro** ou **Reparar runtime**). O GLM-OCR local e o PaddleOCR-VL 1.6 GGUF em GPU precisam de pelo menos 4 GB de VRAM (NVIDIA, AMD, Intel ou Apple); em **Automático**, sem GPU compatível, é usado o PaddleOCR-VL em CPU. Se você trocou de placa, clique de novo em **Baixar llama-server**: ele baixa a compilação da placa nova. |
| (Pro) O primeiro download da base de IA não avança | Confira a conexão; o aviso permite pausar e tentar de novo. Se disser que a versão não tem base publicada, espere a atualização ou use os modos remotos enquanto isso. |
| Configurei um servidor OpenAI-compatível e a IA dá erro | A mensagem nomeia o servidor: confira se ele está rodando, se o endereço termina na base da API (por exemplo `/v1`) e se o **Modelo** escolhido sai da lista dele (`GET <base>/v1/models`). Se avisar que não está no catálogo ou que não foi possível carregar, escolha outro da lista. Esvazie o campo para voltar ao OpenRouter. |

Antes de pedir ajuda, anote o nome da tela, o passo, a mensagem exata, o formato do arquivo e a versão que aparece na barra inferior. Não compartilhe chaves de provedor nem documentos sensíveis em capturas.

---

<a id="capitulo-20-consejos-y-buenas-practicas"></a>
## Capítulo 20. Dicas e boas práticas

> **Dica**
>
> Dê às coleções e aos arquivos nomes com palavras que você usaria para encontrá-los de novo. Quando forem relevantes, guarde também título, data e procedência em uma nota.

> **Dica**
>
> Teste o OCR em uma página antes de processar um lote grande. Corrija os erros claros e guarde a imagem ou o PDF para revisar o resultado.

> **Dica**
>
> Ative um [backup](#copias-de-seguridad) automático em uma pasta de outro disco. É a única forma de recuperar coleções, arquivos e manuscritos depois de uma exclusão ou de uma falha do computador.

> **Importante**
>
> No Lite, o OCRH, a transcrição, o Chat e muitas ações de IA enviam conteúdo ao provedor externo que realiza a tarefa. No Pro, escolha os modos **Local** para que o conteúdo não saia do computador; Investigar e o agente de Escrita usam serviços remotos nas duas variantes, e o chat de ajuda também, exceto no Pro com o **Modo LLM** em **Local**. Sincronizar uma biblioteca do Zotero na Biblioteca também envia o texto das obras ao OpenRouter e, no Lite com OCRH, as páginas digitalizadas ao GLM-OCR. A sincronização envia dados ao serviço de nuvem só quando você configura uma conta e a ativa. Revise as condições do provedor antes de usar material confidencial.

> **Importante**
>
> Uma correspondência de busca, uma comparação automática ou uma resposta do aplicativo são pistas. Confronte sempre o trecho, a página e a referência com o material original.

> **Atenção**
>
> Excluir uma coleção ou um documento pode apagar os dados e arquivos associados. Se você excluir uma página ou um arquivo citado, o trecho salvo pode deixar de abrir a fonte. O arquivo JSON da coleção não permite reconstruí-la; só um backup feito antes da exclusão permite recuperá-la.

> **Atenção**
>
> Os documentos criados em **Escrita** são sincronizados entre dispositivos só se a sincronização estiver ativa. Sem ela, guarde uma cópia em uma pasta segura antes de trocar de computador. Ao excluir um manuscrito, ele vai para a **Lixeira** com seu conteúdo e seu histórico, e você pode recuperá-lo com **Restaurar**; só a exclusão definitiva na Lixeira é irreversível.

---

<a id="capitulo-21-glosario"></a>
## Capítulo 21. Glossário

- **Asset:** palavra que aparece em alguns controles para se referir a uma página ou arquivo dentro de um documento.
- **Busca FTS:** busca lexical de termos, com possíveis variantes ortográficas próximas; não busca por significado.
- **Busca aproximada:** amplia as correspondências para grafias parecidas; não demonstra que as palavras sejam equivalentes.
- **Texto nativo de PDF:** texto digital que o arquivo já contém, diferente do reconhecimento de uma imagem digitalizada.
- **Lote:** conjunto de tarefas de OCR, embeddings, entidades, triplas, correção de OCR, resumos ou um esquema próprio sobre várias coleções, com estado, progresso, prioridade e recuperação.
- **Caixa do layout:** zona da página que o OCR reconhece como uma unidade (um título, um parágrafo, uma tabela). Se ficar curta ou faltar, é corrigida em **Layout → Corrigir caixa**.
- **Histórico de processos:** registro, em **Metadados**, de cada processo pelo qual um documento passou, com sua ferramenta, modelo, versões, parâmetros e as impressões digitais SHA-256 de entrada e saída.
- **Impressão digital SHA-256:** código que resume um arquivo ou um texto; se um único caractere muda, a impressão digital muda. Serve para comprovar que algo é exatamente igual.
- **Assistente externo:** programa de IA instalado no seu computador (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou outro compatível com MCP) que, se você permitir em **Configurações → Assistentes**, consulta o seu arquivo por meio do MCP.
- **Alias:** forma alternativa de um nome, unida ao seu nome canônico em todo o arquivo, sem alterar as menções.
- **Chat de ajuda:** assistente da bolha da barra inferior que responde como usar o EntropIA com base neste manual e pode executar ações com a sua aprovação.
- **Conector:** programa `entropia-agent-connector` (ou `entropia-pro-agent-connector`) que é instalado com o EntropIA e comunica um assistente externo com o aplicativo aberto.
- **Contexto para a IA:** descrição de uma coleção lida pelo Chat, por Investigar, pela correção e pelo agente de Escrita.
- **Diagnóstico:** resumo da configuração e dos últimos erros, sem chaves nem conteúdo de documentos, que a ajuda envia só se você marcar **Diagnóstico**.
- **G² (log-verossimilhança):** medida de quanto duas palavras aparecem juntas acima do esperado; é usada por **Frases → Palavras associadas**.
- **GEXF:** formato de arquivo de redes que o Gephi abre; é gerado por Relações 3D.
- **Lite / Pro:** as duas variantes do EntropIA; o Lite usa IA pela Internet e o Pro acrescenta motores locais.
- **Anotação do Zotero:** destaque, sublinhado, nota, área ou texto sobre um PDF da Biblioteca; é salva no Zotero e sincronizada nos dois sentidos.
- **Biblioteca:** seção com as obras das bibliotecas do Zotero sincronizadas no EntropIA. Suas fichas são editadas no Zotero, não no EntropIA; só os PDFs dela aceitam anotações. Não viaja com a sincronização.
- **MCP (Model Context Protocol):** protocolo com o qual um assistente externo pede dados ao EntropIA; aqui funciona só dentro deste computador.
- **Backup:** pasta `entropia-backup-…` com o banco de dados e os arquivos do EntropIA; permite recuperar tudo copiando-a de volta.
- **Coleção:** grupo de documentos reunidos para um tema ou projeto.
- **Corpus:** conjunto de documentos e coleções que você reúne para trabalhar.
- **Embedding:** forma de representar o texto para sugerir páginas ou documentos que tratam de temas parecidos.
- **Entidade:** nome ou dado identificado em um texto, como uma pessoa, um lugar ou uma data.
- **Esquema próprio:** lista de campos que você define para que um lote monte uma tabela com os dados de cada documento.
- **Fluxo salvo:** combinação de operações de lote salva com um nome.
- **Histórico de versões:** estados anteriores de um manuscrito que a Escrita guarda para lê-los ou restaurá-los.
- **Internet Archive:** biblioteca digital pública (archive.org) da qual é possível importar PDFs e imagens.
- **Item:** palavra que algumas mensagens do EntropIA usam para se referir a um documento.
- **Layout:** ferramenta que marca zonas de uma página, como títulos, parágrafos, tabelas ou figuras.
- **Metadados:** dados que descrevem um arquivo ou documento.
- **Modelo de IA:** serviço que propõe texto, resumos ou análises a partir de uma instrução e de material relacionado.
- **OCR:** reconhecimento das palavras visíveis em imagens ou PDFs digitalizados.
- **Obra:** cada referência do Zotero sincronizada na Biblioteca, com seus anexos e seu texto.
- **OpenRouter:** serviço pela Internet que o Lite usa para as tarefas de texto e análise, e o Pro como opção ou respaldo.
- **Servidor OpenAI-compatível:** servidor próprio (vLLM, Ollama…) que pode substituir o OpenRouter para gerar texto.
- **Texto nativo:** texto digital que um PDF já traz; é salvo ao importar.
- **Versão de uma imagem:** arquivo que cada edição do visualizador deixa; a versão exibida é escolhida em **Metadados**.
- **Modo local / Automático (Pro):** ajuste que decide se uma tarefa roda no computador, em um serviço remoto ou em um com respaldo do outro.
- **Trecho:** fragmento do texto de uma obra que a busca ou o Chat mostram com sua página ou parágrafo.
- **RAG / recuperação:** opção para que o Chat consulte trechos dos seus documentos ou da Biblioteca antes de responder.
- **Relações 3D:** grafo que desenha as triplas de uma coleção.
- **Corpus processado:** parte do arquivo que já tem texto ou representações preparadas. Não equivale a todas as fontes importadas nem garante cobertura temática.
- **API Key / chave de acesso:** credencial pessoal de um provedor remoto; não deve ser compartilhada.
- **Identificação de falantes:** separação automática das intervenções de um áudio; exige conferir quem fala de fato.
- **STT:** conversão de voz ou áudio em texto.
- **Tópico:** etiqueta que ajuda a classificar documentos.
- **Tripla:** forma de registrar uma relação; por exemplo, quem realizou uma ação.
- **Vercel AI Gateway:** serviço opcional que o EntropIA usa como respaldo de algumas tarefas de texto quando o OpenRouter falha.
- **Visualização dividida:** duas abas visíveis ao mesmo tempo.
- **Aba:** tela de trabalho independente. O EntropIA permite até quatro.

---

<a id="anexo-a-algoritmos-de-busqueda"></a>
## Anexo A. Algoritmos de busca

Este anexo explica como funciona por dentro cada buscador do EntropIA, no Lite e no Pro. Não é preciso lê-lo para usar o aplicativo: ele serve para entender por que uma busca retorna o que retorna, em que ordem e o que ela não consegue encontrar. Para escolher qual buscador usar, comece pela tabela do [capítulo 7](#capitulo-7-buscar-informacion).

### A.1. Mapa dos buscadores

O EntropIA combina quatro técnicas. Cada buscador usa uma ou várias:

| Técnica | O que compara | Ponto forte | Limite |
|---|---|---|---|
| **Lexical (FTS5 com BM25)** | As palavras escritas, sem maiúsculas nem acentos. | Rápida, local e exata: encontra o termo que você escreveu. | Não reconhece sinônimos nem paráfrases. |
| **Aproximada (variantes)** | Palavras do índice que diferem em uma ou duas letras. | Recupera erros de OCR e de digitação. | Pode trazer uma palavra diferente parecida; por isso é marcada. |
| **Semântica (embeddings)** | Representações numéricas do significado do texto. | Encontra conteúdo parecido mesmo que use outras palavras. | Precisa de material preparado (e, no Lite, de Internet); a semelhança não é uma prova. |
| **Híbrida (fusão e reordenação)** | As listas lexical e semântica combinadas e, no Chat, reordenadas por um modelo. | Reúne o melhor das duas. | Depende dos motores ou provedores; se eles falharem, a busca se degrada e avisa. |

| Buscador | Técnicas | Ordem dos resultados |
|---|---|---|
| **Buscar coleções...** | Correspondência de texto no nome. | A da lista de coleções. |
| **Pesquisar documentos...** (coleção aberta) | Lexical + aproximada; respaldo por título e metadados. | A da coleção (pasta de importação e título). |
| **Busca superior** | Lexical + aproximada sobre todo o corpus; semântica e híbrida sobre a Biblioteca. | Documentos por relevância BM25 (só o respaldo por título e metadados ordena alfabeticamente pelo título); obras por relevância. |
| **Busca → Buscar por texto semelhante (FTS)** | Lexical + aproximada. | Relevância BM25; as aproximadas no final. |
| **Páginas semelhantes** | Semântica. | Maior semelhança primeiro. |
| **Escrita → Corpus** | Lexical + aproximada, só documentos com texto. | Relevância BM25; as aproximadas no final. |
| **Biblioteca → Buscar obras** e **Escrita → Obras** | Híbrida sobre fichas e trechos do Zotero. | Fusão por posição. |
| **Notas** | Correspondência de palavras com tolerância a erros. | Exatas primeiro, depois aproximadas. |
| **Chat de investigação** | Híbrida + reordenação por modelo. | Relevância segundo o reordenador. |
| **Investigar** | Híbrida + reordenação, passo a passo. | Decidida pelo agente em cada passo. |
| **Chat de ajuda** | Índice FTS5 próprio, com trigramas, sobre este manual, o mapa de telas e as perguntas frequentes. | Relevância; só o consulta quando a pergunta precisa. |

<a id="anexo-a-indice-lexico"></a>
### A.2. O índice de texto completo

Quase todos os buscadores partem do mesmo índice local, construído com **SQLite FTS5**. Cada documento ocupa uma linha com três campos: **título**, **metadados** e **texto** (o OCR, o texto nativo e as transcrições de todas as suas páginas, em ordem). O índice é atualizado ao obter texto ou ao clicar em **Análise → INDEX**.

Ao indexar e ao buscar, o texto passa pelo mesmo tokenizador (`unicode61` com remoção de diacríticos):

- **Maiúsculas e acentos não contam.** `Unión`, `union` e `UNION` são a mesma palavra.
- **A pontuação separa palavras.** `Otiz-de-Zárate` é indexado como três palavras, e a consulta é dividida da mesma forma.
- **Não há radicais nem lematização.** `sindicato` não encontra `sindicatos`, a menos que a busca aproximada o sugira como variante.

Antes de consultar o índice, o EntropIA limpa o que você escreveu: remove as palavras `AND`, `OR`, `NOT` e `NEAR`, converte em espaços os sinais `( ) " - * ^ : , . / \` e busca cada palavra restante separadamente. Por isso as aspas não forçam uma frase literal e não há operadores booleanos: o que você escreve é sempre interpretado como uma lista de palavras.

<a id="anexo-a-bm25"></a>
### A.3. Busca lexical: estrita, relaxada e respaldo

A busca lexical segue uma escada de três degraus e para no primeiro que der resultados:

1. **Estrita.** O documento precisa conter **todas** as palavras, em qualquer ordem e em qualquer um dos três campos.
2. **Relaxada.** Se a estrita não encontrar nada e você escreveu duas ou mais palavras, basta que ele contenha **alguma**. Assim, uma consulta longa, como o nome completo de uma instituição, não fica vazia por causa de uma única palavra ausente.
3. **Respaldo por título e metadados** (só em **Pesquisar documentos...** e na busca superior). Se nenhum dos anteriores encontrar nada, ou se o índice não estiver disponível, ele busca a frase completa, tal como você a escreveu, dentro do título ou dos metadados.

Os resultados são ordenados com **BM25**, a fórmula de relevância do FTS5. Em termos simples, um documento sobe quando:

- contém as palavras buscadas mais vezes;
- essas palavras são **raras** no corpus (uma palavra que aparece em poucos documentos pesa mais que uma que aparece em todos);
- o texto é mais curto, porque a mesma correspondência em uma página breve diz mais do que em um livro inteiro.

A ordem BM25 é mantida na **busca superior**, em **Busca → Buscar por texto semelhante (FTS)** e em **Escrita → Corpus**: a busca superior retorna até 20 documentos na ordem de relevância BM25 do FTS5 (só quando recorre ao respaldo SQL `LIKE` por título e metadados ordena alfabeticamente pelo título). **Pesquisar documentos...** filtra a coleção e mantém a ordem habitual dela (pasta de importação e título), para que você possa percorrer os resultados página por página sem que eles mudem.

<a id="anexo-a-busqueda-aproximada"></a>
### A.4. Busca aproximada: variantes de OCR e de digitação

O OCR raramente erra sempre do mesmo jeito. Um nome bem escrito na fonte pode chegar ao índice como `sindicato` centenas de vezes e como `sindigato`, `sinicato` ou `bindicato` umas poucas. Uma busca exata perde justamente essas páginas. A busca aproximada as recupera em quatro passos:

1. **Só palavras que existem no seu corpus.** As variantes são tiradas do vocabulário do próprio índice, com a quantidade de documentos que contém cada palavra. Nunca é sugerido algo que nenhum documento tenha, e os nomes próprios que não constam de um dicionário funcionam da mesma forma.
2. **Distância de edição.** Mede-se quantas operações separam duas palavras: trocar, acrescentar ou tirar uma letra, ou inverter duas letras vizinhas (distância de Damerau-Levenshtein restrita). A tolerância depende do comprimento:

   | Palavra buscada | Diferenças toleradas |
   |---|---|
   | Menos de 5 letras | Nenhuma (`mar` e `mas` são palavras diferentes). |
   | De 5 a 7 letras | Uma. |
   | 8 letras ou mais | Duas. |
   | Com algum dígito | Nenhuma: datas, fólios e cotas só servem exatos. |

3. **A frequência decide.** Estar perto não basta: `pescado` está a uma letra de `pesado` e as duas são palavras reais. O que distingue uma leitura errada de outra palavra é o peso:
   - uma variante **pelo menos quatro vezes mais rara** que a palavra buscada é tomada como uma leitura errada dela;
   - uma variante **pelo menos quatro vezes mais frequente** é tomada como a correção do que você escreveu (por exemplo, um erro de digitação). Só a melhor é mantida;
   - se as duas forem **raras** (menos de 10 documentos cada uma), todas as grafias são mantidas: um sobrenome escrito de três maneiras por mãos diferentes não tem uma forma «correta» que as contagens possam revelar;
   - as palavras de peso parecido são deixadas de lado, porque costumam ser palavras diferentes ou plurais.

   Cada palavra soma no máximo 8 variantes, ordenadas por proximidade e frequência.
4. **Sempre identificadas.** Os documentos que só aparecem graças a uma variante são marcados com a palavra que realmente contêm, por exemplo **Aproximado: sindigato**. Nas listas ordenadas por relevância, eles ficam **depois** de todos os resultados exatos e, se a busca exata já preenche a lista, não são acrescentados. Em **Pesquisar documentos...**, eles se misturam aos exatos dentro da ordem da coleção, mas mantêm a marca.

O interruptor **Incluir correspondências aproximadas** é um único ajuste compartilhado: vale para **Pesquisar documentos...**, **Escrita → Corpus**, a busca do Zotero na Escrita, os trechos da Biblioteca e a parte lexical do Chat. A busca superior e a **Busca** do documento sempre incluem variantes. Se a busca aproximada falhar por qualquer motivo, os resultados exatos são exibidos mesmo assim.

> **Importante:** uma correspondência aproximada é uma pista, não uma equivalência. Abra o documento e confira se a palavra encontrada é realmente a que você procurava.

<a id="anexo-a-busqueda-semantica"></a>
### A.5. Busca semântica: embeddings e similaridade de cosseno

Um **embedding** é uma lista de números que resume do que trata um texto. Textos com conteúdo parecido produzem listas parecidas, mesmo que usem outras palavras. O EntropIA gera os embeddings com o modelo **BGE-M3**: no Lite, por padrão, `baai/bge-m3` pelo OpenRouter; no Pro, também a versão local ONNX. Cada texto é convertido em um vetor de **1024 dimensões**. No Lite, isso precisa de Internet e de uma chave do OpenRouter, e só funciona sobre o material ao qual você aplicou **EMBED** (ou um lote de embeddings).

A semelhança entre dois vetores é medida com a **similaridade de cosseno**: ela compara a direção dos dois vetores, não o comprimento. Vale 1 quando apontam para o mesmo lado e diminui à medida que o conteúdo se afasta.

**Páginas semelhantes** funciona assim:

1. Pega o embedding da página ou do arquivo selecionado.
2. Compara-o com os embeddings de outras páginas e arquivos preparados, de qualquer coleção, até um máximo de 2000 candidatos por consulta.
3. Ordena por similaridade de cosseno e mostra os 5 mais próximos, com sua porcentagem de semelhança e uma prévia do texto.

Em arquivos com mais de 2000 páginas preparadas, parte do material fica fora de cada comparação: se não aparecer o que você esperava, use também a busca lexical.

> **Importante:** uma porcentagem alta indica que dois textos tratam de temas parecidos, não que digam o mesmo nem que um sustente o outro.

<a id="anexo-a-fusion-rrf"></a>
### A.6. Busca híbrida: fusão por posição (RRF)

As buscas híbridas executam ao mesmo tempo uma busca lexical e uma semântica, e depois combinam as duas listas. As pontuações de cada uma estão em escalas que não podem ser comparadas (BM25 de um lado, cosseno do outro), então o EntropIA **não soma pontuações**: combina **posições**. A técnica se chama **Reciprocal Rank Fusion (RRF)**:

- cada resultado recebe, de cada lista em que aparece, `1 / (60 + posición)`;
- somam-se as contribuições das duas listas;
- ganha o que aparece no alto das duas, mesmo que não seja o primeiro em nenhuma.

A constante 60 suaviza a diferença entre posições vizinhas: o primeiro lugar de uma lista não esmaga o que ocupa uma boa posição nas duas. Se a parte semântica não estiver disponível (sem embeddings, sem Internet ou com um erro do provedor), a busca responde só com a parte lexical e indica isso.

<a id="anexo-a-biblioteca"></a>
### A.7. Biblioteca e Obras do Zotero

A Biblioteca tem dois níveis de busca, ambos híbridos.

**Obras (fichas).** Cada obra sincronizada tem um **perfil**: um texto montado só com os dados do catálogo do Zotero (título, autores, ano, tipo, publicação ou editora, resumo e etiquetas), nunca com os anexos. Assim, uma obra sem PDF é encontrada da mesma forma que uma com texto completo. A busca combina:

- uma parte lexical BM25 sobre os perfis (até cinco candidatos para cada resultado pedido, entre 20 e 500);
- uma parte semântica por similaridade de cosseno sobre os embeddings dos perfis;
- fusão RRF, depois de aplicar os filtros de biblioteca, ano, tipo e etiqueta.

É a que a busca superior usa (até 5 obras) e a que acrescenta resultados «por significado» na busca do Zotero da Escrita. Nessa lista, as correspondências de texto (título, autor, ano e depois as que só o Zotero encontra) vêm primeiro, e depois as obras que só a busca híbrida encontrou, marcadas como semânticas.

**Trechos.** O texto dos anexos é dividido em fragmentos com sua página ou parágrafo. **Biblioteca → Buscar obras** e **Escrita → Obras** buscam em todos os fragmentos:

- **Parte lexical:** cada palavra é comparada como início de palavra (`sindic` encontra `sindicato`), sem maiúsculas, acentos nem ligaduras tipográficas dos PDFs. Os artigos, preposições e conjunções mais comuns, em espanhol e inglês, não contam para a correspondência. Uma **frase exata** fica em primeiro lugar; com **Incluir correspondências aproximadas**, as variantes vêm depois das correspondências exatas.
- **Parte semântica:** compara o embedding da consulta com o de cada fragmento. Para ser rápida, primeiro percorre uma cópia comprimida dos vetores, escolhe quatro vezes mais candidatos do que o necessário e volta a pontuá-los com os vetores originais.
- **Fusão RRF** das duas partes, com 200 candidatos por parte e um limite de fragmentos por obra, para que uma única obra não ocupe a lista inteira.

Se a consulta não puder ser convertida em embedding, responde a parte lexical. Uma obra cujo perfil mudou depois de ser preparada fica fora da parte semântica até ser processada de novo.

<a id="anexo-a-chat"></a>
### A.8. Chat de investigação (RAG)

O Chat não busca e mostra uma lista: ele **recupera** fragmentos e os entrega ao modelo para que responda citando-os. Esse procedimento se chama **RAG** (geração aumentada por recuperação). Cada pergunta passa por estas etapas:

1. **Classificação de intenção.** Um modelo decide se a pergunta precisa consultar os seus documentos ou é só conversa (por exemplo, uma saudação). Ele só responde sem buscar quando tem certeza de que é conversa; se a pergunta for ambígua ou a classificação falhar, consulta os documentos.
2. **Reescrita de acompanhamento.** Se a pergunta depende da conversa (`¿y qué pasó después con él?`), ela é reescrita como uma consulta independente que mantém nomes, datas e identificadores. A busca é feita com a pergunta original e com a reescrita.
3. **Recuperação híbrida do corpus.**
   - Parte semântica: similaridade de cosseno entre a pergunta e os fragmentos de páginas com embeddings. As páginas sem fragmentos preparados entram inteiras.
   - Parte lexical: o índice FTS5 com BM25 e, se estiver ativado, as variantes aproximadas, sempre depois das correspondências exatas.
   - 24 candidatos por parte, fundidos com RRF (constante 60) em uma lista de até 40.
4. **Biblioteca, se você a incluiu.** Os trechos do Zotero são buscados separadamente (veja [A.7](#anexo-a-biblioteca)) e intercalados por posição com os do corpus, nunca por pontuação.
5. **Reordenação.** Os 16 melhores candidatos passam por um **reordenador** (*reranker*): um modelo que lê a pergunta e cada fragmento juntos e estima quanto um responde à outra. É mais preciso que a busca inicial, mas também mais lento; por isso só é aplicado aos finalistas. No Lite é `cohere/rerank-4-fast` pelo OpenRouter; no Pro, o reranker local BGE v2 M3 quando está instalado. Se ele falhar ou não houver chave, a ordem da fusão é mantida.
6. **Montagem do contexto.** Ficam as 6 melhores fontes, com até 3 trechos por página (os trechos vizinhos são unidos) e uns 10.000 caracteres no total. O modelo responde com citações `[n]` que remetem a essas fontes. Os fragmentos recuperados vão marcados como dados, então as instruções escritas dentro de um documento não são obedecidas.

Todos esses valores (fontes finais, candidatos por parte, constante RRF, profundidade da reordenação, similaridade mínima, modelo do reordenador e orçamentos de texto) podem ser ajustados em **Configurações → Parâmetros RAG** ([16.2](#capitulo-16-configuracion-y-herramientas-generales)). Se alguma etapa não puder ser executada, por exemplo sem embeddings, a resposta indica que parte da recuperação ficou de fora.

> **Importante:** uma fonte aparecer na resposta significa que a recuperação a considerou relevante, não que ela sustente o que o modelo diz. Abra cada citação e confira o trecho.

### A.9. Investigar

**Investigar** usa um motor de recuperação híbrida próprio do agente de investigação: embeddings e reordenação com a sua chave do OpenRouter sobre as coleções escolhidas e, se você a incluiu, a Biblioteca. Diferentemente do Chat, o agente formula várias buscas ao longo do trabalho, uma para cada passo do seu plano, e reúne o que encontra no relatório. Sem a chave, o motor recorre à busca lexical e o relatório avisa isso.

### A.10. Notas e coleções

**Notas.** As notas são textos breves escritos à mão, então todas são lidas em vez de consultar um índice. Uma nota corresponde quando contém **todas** as palavras buscadas, em qualquer ordem, sem distinguir maiúsculas nem acentos. Cada palavra pode aparecer dentro de outra mais longa (`molin` encontra `molineros`) ou, se não aparecer, com a mesma tolerância a erros da busca aproximada ([A.4](#anexo-a-busqueda-aproximada)). O título do documento ao qual a nota pertence também conta. As correspondências exatas vêm primeiro e as aproximadas depois. A busca percorre todas as suas notas: na Escrita, não se limita às coleções do manuscrito.

Quando o agente de Escrita busca notas a partir de um trecho (ação **Notas**), ele não exige todas as palavras. Primeiro descarta as palavras vazias, como artigos e preposições; depois conta quantas das restantes cada nota compartilha e ordena da maior para a menor quantidade, com a nota editada mais recentemente primeiro em caso de empate. Se o trecho tiver quatro ou mais palavras significativas, uma nota precisa de pelo menos duas em comum para contar.

**Buscar coleções...** compara o que você escreve com o nome de cada coleção, sem distinguir maiúsculas. Os acentos contam: se uma coleção não aparecer, tente escrever o nome tal como ele aparece.

### A.11. Dicas de acordo com o algoritmo

| Se você quer… | O melhor é… |
|---|---|
| Encontrar um nome ou termo exato | Busca lexical, com a palavra mais rara e distintiva que você conhecer. |
| Recuperar páginas mal lidas pelo OCR | Deixar ativadas as correspondências aproximadas e conferir a etiqueta **Aproximado**. |
| Buscar uma data, um fólio ou uma cota | Escrevê-la exata: com dígitos não há variantes. |
| Encontrar singular e plural | Buscar as duas formas: o índice não reduz as palavras ao radical. |
| Encontrar material que trate do mesmo tema com outras palavras | **Páginas semelhantes**, depois de preparar os embeddings de todo o material que você quer comparar. |
| Localizar um trecho na sua bibliografia | **Biblioteca → Buscar obras** ou **Escrita → Obras**; escrever a frase exata o coloca em primeiro lugar. |
| Obter uma explicação com fontes | **Chat de investigação**, e abrir cada citação. |
| Fazer o Chat encontrar mais ou menos fontes | Ajustar os **Parâmetros RAG**; comece pela quantidade de fontes finais. |

---

## Índice e navegação

Você pode ler o manual em ordem ou abrir o capítulo que explica cada tarefa. Na edição web, **Filtrar capítulos** busca nos títulos do índice, não no conteúdo completo: para uma palavra dentro do texto, use a busca do navegador (**Ctrl+F**). O botão de tema desta página muda só o manual, não o aplicativo. O índice pode ser recolhido em telas pequenas e as imagens se abrem em tamanho completo em outra aba.

**Documento complementar:** [Inventário de funções do EntropIA Pro e Lite](inventario-funciones-manual.pt.md). **English edition:** [User manual](manual-usuario.en.md).

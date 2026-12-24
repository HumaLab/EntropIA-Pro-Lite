# Perguntas frequentes da ajuda no aplicativo

Respostas determinísticas que a ajuda dá neste computador, sem consultar o OpenRouter (S10).
Cada resposta foi tirada do manual do usuário, com os mesmos nomes de botões e menus.

## Primeiros passos

### Como crio minha primeira coleção?
Variantes: criar coleção; nova coleção; montar uma coleção; como criar uma coleção
Fonte: Capítulo 1. Inicio rápido › 1.3. Crear o seleccionar una colección

1. Em **Coleções**, clique no botão **Nova coleção** (ou no botão em forma de pasta com sinal de mais do explorador lateral).
2. Digite um **Nome da coleção**, por exemplo `Imprensa local, 1930–1940`. A **Descrição (opcional)** pode ficar vazia.
3. Clique em **Criar coleção** e confira se o novo cartão aparece; clique no nome dele para abri-lo.

### Como importo um PDF?
Variantes: importar pdf; enviar um pdf; adicionar arquivos à coleção; carregar pdf
Fonte: Capítulo 4. Crear y organizar una colección de documentos › 4.2. Importar archivos

1. Dentro da coleção, clique em **Importar documento** ou arraste os arquivos do gerenciador de arquivos do sistema para a coleção.
2. Escolha um ou vários PDFs, imagens ou áudios compatíveis e confirme.
3. Espere terminar: o **Resumo da importação** indica quantos foram importados, ignorados ou falharam.
4. A importação não executa OCR nem transcreve áudio (só salva automaticamente o **texto nativo** dos PDFs digitais): para páginas digitalizadas, imagens ou áudios, continue em **Texto**.

### Como abro um documento?
Variantes: abrir documento; ver um documento; entrar em um documento; visualizar documento
Fonte: Capítulo 5. Trabajar con documentos, páginas y archivos › 5.1. Abrir y recorrer un documento

1. Na coleção, selecione o cartão do documento.
2. Navegue com **Página anterior** e **Próxima página**, ou pelo explorador lateral.
3. Aproxime ou afaste com os controles de zoom do visualizador. Se toda a interface parecer pequena, ajuste **Configurações → Aparência → Zoom**.

### Como obtenho o texto de um PDF digitalizado?
Variantes: texto de pdf digitalizado; ler pdf escaneado; extrair texto de digitalização; pdf escaneado sem texto
Fonte: Capítulo 18. Ejemplos paso a paso › 18.1. Tengo un PDF escaneado y quiero buscar su contenido

1. Abra o PDF, escolha a página e abra **Texto** no painel direito.
2. Clique em **OCRL** ou **OCRH** (ou em **Todas as páginas** para processar todas as páginas pendentes do PDF). O **OCRL** roda no seu computador, grátis e sem chave: no Pro ele vem com a base de IA do Pro; no Lite, o seu pacote é baixado uma única vez (67 MiB). No Lite, o **OCRH** precisa de conexão e do **GLM-OCR** configurado e ativo em **Configurações → APIs remotas**; no Pro, pode ser local, conforme **Configurações → Motores** e **Modelos locais**.
3. Compare o texto com a imagem e corrija nomes ou números. Se faltar um parágrafo inteiro, corrija essa caixa em **Layout** em vez de digitá-lo à mão.
4. Pesquise uma palavra; se ela não aparecer, use **Análise → INDEX** e repita a busca.

### Como faço OCR de um documento?
Variantes: reconhecer texto; tirar texto de imagem; extrair texto de imagem
Fonte: Capítulo 6. Obtener texto de documentos › 6.1. OCR de PDF o imagen

1. Selecione um PDF ou uma imagem compatível e abra **Texto** no painel direito.
2. Clique em **OCRL**, que lê no seu computador, ou em **OCRH**; em um PDF de várias páginas você também pode usar **Todas as páginas**. No Lite, o **OCRH** precisa do **GLM-OCR** em **Configurações → APIs remotas**; no Pro, do motor escolhido em **Configurações → Motores** e baixado em **Modelos locais**.
3. Leia o resultado comparando com a página original e corrija à mão os erros que importam.
4. Converta para PNG ou JPG as imagens WebP, TIFF ou TIF antes de reconhecê-las com o GLM-OCR: esse provedor não aceita esses formatos.

### Como transcrevo um áudio?
Variantes: transcrever áudio; passar áudio para texto; stt; converter áudio em texto
Fonte: Capítulo 6. Obtener texto de documentos › 6.3. Transcribir audio

1. Abra o áudio, confira se ele pode ser reproduzido e ouça um trecho.
2. No painel **Texto**, escolha **STT** e espere a transcrição. Importar ou reproduzir não a inicia.
3. Revise o texto junto com o áudio e corrija nomes, datas e turnos de fala.
4. Para mantê-la fora do EntropIA, copie o campo editável para um arquivo seu: o áudio não tem o menu **Baixar**.

### Como excluo uma imagem?
Variantes: excluir imagem; apagar página; excluir página ativa; remover imagem
Fonte: Capítulo 5. Trabajar con documentos, páginas y archivos › 5.6. Eliminar un documento o una página

1. Para remover só a página ou o arquivo aberto, use **Excluir a página ativa** ao lado do caminho dessa aba.
2. Para remover o documento inteiro com seus arquivos e dados, use a lixeira do cartão dele.
3. Confira o nome e a confirmação: não há como desfazer; só um backup anterior permite recuperá-lo.

### Como cadastro minha chave do OpenRouter?
Variantes: chave openrouter; api key openrouter; configurar openrouter; inserir chave do openrouter
Fonte: Capítulo 16. Configuración y herramientas generales › 16.1. Configurar proveedores

1. Abra **Configurações → APIs remotas**, procure **OpenRouter** e confira se **Usar esta API** está ligado.
2. Cole a chave em **Chave de API** e clique em **Testar conexão**.
3. Quando o teste der certo, clique em **Salvar alterações**: testar não salva a chave.
4. Mantenha um **Modelo generativo** e um **Modelo de embeddings** válidos para a sua conta.

### Como busco uma palavra nos meus documentos?
Variantes: buscar uma palavra nos meus documentos; pesquisar nos meus documentos; procurar palavra
Fonte: Capítulo 7. Buscar información › 7.1. Buscar una palabra o varios términos

1. Digite o termo na busca da barra superior ou em **Busca**.
2. Abra o resultado e confira o trecho no documento original.
3. Se o texto recém-reconhecido não aparecer, abra **Análise** nesse documento, clique em **INDEX** e busque de novo.
4. Tente outra grafia ou uma parte característica da frase se o OCR produziu uma variante.

### Como exporto o texto de um documento?
Variantes: exportar texto; baixar texto; copiar texto extraído; salvar texto
Fonte: Capítulo 6. Obtener texto de documentos › 6.4. Comprobar, copiar y descargar

1. Abra a página e expanda **Texto extraído** sobre o visualizador (imagens e PDFs com OCR).
2. Use **Copiar** ou **Baixar → Markdown / PDF / Word (.docx)**.
3. A transcrição de um áudio não tem esse menu: copie manualmente o campo editável dela.
4. Para guardar tudo (base e arquivos), use os backups: downloads avulsos não permitem recuperar o EntropIA.

## Perguntas frequentes

### Importei um documento mas não vejo nenhum texto, o que faço?
Variantes: não há texto depois de importar; importar sem texto; texto vazio após importar; documento importado sem texto
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. É normal: a importação não executa OCR nem transcreve automaticamente (só salva o **texto nativo** dos PDFs digitais); as páginas digitalizadas e imagens ficam sem texto até você reconhecê-las.
2. Abra **Texto** e use **OCRL** ou **OCRH** para uma imagem ou um PDF compatível, ou **STT** para passar o áudio para texto.
3. Se o texto já existe e você não o encontra, prepare-o com **Análise → INDEX**.

### O reconhecimento confunde letras e palavras, como corrijo?
Variantes: erros de reconhecimento; letras mal reconhecidas; corrigir palavras mal lidas; ocr com erros
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Compare o resultado com a imagem e corrija à mão o que for necessário em **Texto extraído**.
2. Em fotos, use PNG ou JPG e confira se a imagem não está borrada, inclinada ou escura.
3. Se faltar um parágrafo inteiro ou o final de um bloco, corrija essa caixa em **Layout** em vez de repetir o OCR.

### O OCRH não está disponível ou dá erro, como verifico?
Variantes: ocrh não funciona; ocrh dá erro; erro de reconhecimento remoto; ocrh indisponível
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. No Lite, o OCRH precisa de internet (o **OCRL** não): verifique a conexão, abra **Configurações → APIs remotas → GLM-OCR**, confira se **Usar esta API** está ligado, teste a conexão e clique em **Salvar alterações**.
2. No Pro, verifique o **Modo OCRH** em **Configurações → Motores**, confira os modelos e o `llama-server` em **Modelos locais** e o estado do ambiente em **Dependências de IA** (ou use o **OCRL** se você não tiver uma GPU compatível).
3. Converta para PNG ou JPG as imagens WebP, TIFF ou TIF antes de reconhecê-las com o GLM-OCR.

### O OpenRouter ficou sem crédito ou não responde, o que faço?
Variantes: sem crédito openrouter; openrouter não responde; erro de crédito; openrouter sem saldo
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Verifique sua conta do OpenRouter e confira se **Usar esta API** está ligado em **Configurações → APIs remotas → OpenRouter**: a chave não equivale a crédito nem à disponibilidade de cada modelo.
2. Se você configurou o fallback do **Vercel AI Gateway**, a correção, os resumos, as entidades, as triplas, os esquemas e o Chat continuam pelo Vercel; Investigar, o Agente de Escrita e os embeddings não. No Pro você também pode mudar o **Modo LLM** para **Local** em **Configurações → Motores** para usar o Gemma no seu computador sem crédito do OpenRouter.
3. Tente de novo quando o problema estiver resolvido.

### A primeira transcrição com o AssemblyAI falha, o que verifico?
Variantes: transcrição falhou; erro 401 assemblyai; salvar alterações assemblyai; assemblyai não transcreve
Fonte: Capítulo 16. Configuración y herramientas generales › 16.1. Configurar proveedores

1. Abra **Configurações → APIs remotas → AssemblyAI**, confira se **Usar esta API** está ligado e se a chave é a correta.
2. Clique em **Testar conexão** e depois em **Salvar alterações**: testar não salva a chave, e sem salvar a transcrição falha.
3. Tente a transcrição de novo com **STT** em **Texto**.

### Os PDFs não abrem no meu Mac, o que faço?
Variantes: pdf não abre mac; macos antigo pdf; safari pdf não abre; pdf não abre no mac
Fonte: Capítulo 2. Introducción a EntropIA Pro y Lite › 2.1. Qué necesitás para cada tarea

1. O visualizador de PDF precisa do Safari 16.4, que vem com o **macOS 13.3 Ventura ou posterior**: atualize o sistema.
2. Em versões anteriores os PDFs não abrem; não é um problema dos seus arquivos.
3. Depois de atualizar, abra o documento de novo.

### Um documento não aparece, como o localizo?
Variantes: documento perdido; documento não aparece; localizar documento; não encontro um documento
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Abra a coleção correta e limpe os filtros.
2. Pesquise pelo nome em **Pesquisar documentos...** ou use a busca superior.
3. Se você o excluiu, só um backup anterior permite recuperá-lo.

### Uma busca não retorna resultados, o que faço?
Variantes: busca sem resultados; palavra sem resultados; indexar texto; pesquisa não encontra nada
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Confira se a página correta tem texto reconhecido.
2. Em **Análise**, clique em **INDEX** e tente uma palavra mais curta ou escrita de outra forma.
3. Verifique se você está buscando na coleção correta.

### Páginas semelhantes não mostra resultados, o que falta?
Variantes: páginas semelhantes vazio; por que não aparecem páginas semelhantes; não mostra páginas semelhantes; páginas similares vazio
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Confira se a página ou o arquivo tem texto e se o **EMBED** terminou em **Análise**.
2. No Lite, verifique a chave e se **Usar esta API** está ligado em **Configurações → APIs remotas → OpenRouter**; no Pro, você pode usar o **ONNX local (BGE-M3)** em **Configurações → Motores** (conferindo o download em **Modelos locais**) ou o modo remoto do OpenRouter.
3. Prepare também os outros materiais que você quer comparar: uma única página com embeddings não basta.

### Meu lote ficou pausado, como o retomo?
Variantes: lote pausado; retomar lote; lote parado; continuar lote
Fonte: Capítulo 14. Procesamiento por lotes › Capítulo 14. Procesamiento por lotes

1. Abra **Configurações → Lotes** e entre em **Lotes ativos e recuperados → Ver detalhe**.
2. Verifique os pendentes, interrompidos e com falha antes de continuar.
3. Use **Retomar** quando o estado permitir; ao reabrir o aplicativo, o aviso de recuperação permite **Manter pausado** ou **Retomar**.

### Como faço um backup de tudo?
Variantes: backup; cópia de segurança; fazer backup do entropia; salvar tudo
Fonte: Capítulo 17. Exportar, descargar y respaldar › 17.3. Copias de seguridad

1. Abra **Configurações → Backups** e em **Pasta de backup** clique em **Escolher pasta** (de preferência em outro disco).
2. Escolha o **Backup automático** e quantos manter em **Backups a manter**.
3. Clique em **Fazer backup agora**; ao terminar, aparece **Backup salvo em** com o caminho.
4. Não há botão para restaurar: copie de volta à mão com o EntropIA fechado.

### Como conecto o Zotero ao EntropIA?
Variantes: conectar zotero; conexão zotero; vincular zotero; integrar zotero
Fonte: Capítulo 12. Zotero y Biblioteca › 12.1. Conectar Zotero

1. Abra o Zotero e ative **Permitir que outros aplicativos se comuniquem com o Zotero** em **Editar → Configurações → Avançado**.
2. No EntropIA, crie ou abra um manuscrito em **Escrita**, mostre o painel de pesquisa e escolha **Zotero**.
3. Quando o Zotero responder, a aba mostra as referências e habilita **Atualizar**.

### O Zotero não aparece em Escrita, o que verifico?
Variantes: zotero não aparece; escrita sem zotero; permitir comunicação zotero; zotero não conecta
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Abra o Zotero e habilite **Permitir que outros aplicativos se comuniquem com o Zotero** em **Editar → Configurações → Avançado**.
2. Volte para **Escrita → Zotero** e use **Atualizar** se estiver disponível.
3. Se você abriu o Zotero depois, troque de aba do painel e volte para **Zotero** para conferir a conexão.

### Minhas anotações não chegam ao Zotero, o que falta?
Variantes: anotações não sincronizam; permissão de escrita zotero; verificar chave zotero; anotações não aparecem no zotero
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Leia o aviso do painel **Anotações**.
2. É necessária uma chave da Web API com permissão de escrita na biblioteca pessoal: verifique-a em **Configurações → APIs remotas → Zotero → Verificar chave**, da mesma conta que está aberta no Zotero. Não é possível anotar em grupos.
3. Sem conexão, elas ficam **Pendente**; clique em **Sincronizar com o Zotero** quando ela voltar.

### Me cadastrei na nuvem mas não sincroniza, o que faço?
Variantes: cadastro não sincroniza; entrar sincronização; não consigo sincronizar; nuvem não sincroniza
Fonte: Capítulo 15. Sincronización y nube › 15.1. Iniciar sesión y sincronizar

1. Depois de **Registrar conta**, clique em **Entrar**: o cadastro não inicia a sincronização.
2. Use **Sincronizar agora** ou ative a **Sincronização automática** com um intervalo em minutos.
3. Verifique o indicador inferior, a conexão e a sessão em **Configurações → Sincronização**; não apague dados como teste.
4. Se faltarem as coleções ou as fotos, escolha **Tudo** em **O que você quer sincronizar?** e confirme, com conexão; seus outros computadores a adotam na próxima sincronização. A opção padrão, **Só escritos**, sincroniza apenas os documentos de Escrita.
5. Se faltar espaço na nuvem, com **Só escritos** use **Liberar espaço na nuvem**: remove coleções, fotos e arquivos da nuvem, não dos seus computadores. Se depois você escolher **Tudo**, eles são enviados de novo.

### O Internet Archive diz restrito ou o download foi interrompido, o que faço?
Variantes: archive restrito; download interrompido archive; retomar importação archive; internet archive não baixa
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Se aparecer **restrito**, **criptografado** ou **privado**, o Internet Archive não permite baixá-lo: procure outra edição ou um derivado disponível.
2. Se foi interrompido, abra de novo a caixa de diálogo do Internet Archive e use **Importações em andamento → Retomar importação** (ou **Continuar a fila** se você estava importando uma busca inteira em lotes).
3. A importação não executa OCR: depois use **OCRL**, **OCRH** ou um lote.

### Não encontro Baixar em uma transcrição, como a salvo?
Variantes: baixar transcrição; salvar transcrição; copiar transcrição; exportar transcrição
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Esse menu só existe para OCR de imagens e PDFs em **Texto extraído** sobre o visualizador.
2. Selecione e copie manualmente o texto do campo editável da transcrição para um arquivo seu.
3. Guarde também o áudio original.

### O OCRC mudou meu texto sem perguntar, como volto atrás?
Variantes: restaurar texto original; correção automática; desfazer correção; voltar ao ocr original
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. É assim mesmo: o **OCRC** aplica a correção ao terminar, sem pedir aceitação.
2. Em **Texto extraído** sobre o visualizador, use **Restaurar OCR original** para voltar ao texto anterior.
3. Se você editou o texto à mão depois de corrigir, guarde à parte o que quiser manter.

### Salvar alterações falha depois de colar uma chave, o que verifico?
Variantes: a chave não é salva; erro ao salvar chave; validação de prompts; não consigo salvar a chave
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Leia a mensagem e a aba indicada: também são validados **Prompts**, **Parâmetros do modelo**, **Parâmetros RAG**, **Agente** e **Ajuda**.
2. Se o salvamento levar você para outra aba, corrija o parâmetro indicado.
3. Tente de novo depois de corrigir.

### Analisar seleção está desabilitado em Lotes, o que falta?
Variantes: analisar seleção bloqueado; botão de lote desabilitado; falta chave para o lote; não consigo analisar seleção
Fonte: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Escolha pelo menos uma coleção e uma operação.
2. No Lite, se você marcou **Embeddings**, **Entidades**, **Triplas**, **Correção de OCR**, **Resumos** ou um esquema próprio, primeiro salve a chave e ative **Usar esta API** em **Configurações → APIs remotas → OpenRouter**. No Pro, **Embeddings**, **Entidades**, **Triplas** e **Resumos** podem rodar localmente conforme **Configurações → Motores** (o OpenRouter só é exigido para as operações em modo remoto e para a **Correção de OCR** em lote).
3. Verifique também se há texto: sem texto, essas operações esperam o OCR.

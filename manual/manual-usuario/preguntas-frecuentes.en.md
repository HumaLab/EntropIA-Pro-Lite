# Frequently asked questions in the in-app help

Deterministic answers the help gives on this computer, without consulting OpenRouter (S10).
Each answer is taken from the user manual, with the same names for buttons and menus.

## First steps

### How do I create my first collection?
Variants: create a collection; new collection; make a collection; set up a collection; create colection
Source: Capítulo 1. Inicio rápido › 1.3. Crear o seleccionar una colección

1. In **Collections**, click the **New collection** button (or the folder-with-plus-sign button in the side explorer).
2. Type a **Collection name**, for example `Local press, 1930–1940`. The **Description (optional)** can be left empty.
3. Click **Create collection** and check that the new card appears; click its name to open it.

### How do I import a PDF?
Variants: import a pdf; upload a pdf; add files to a collection; add a pdf
Source: Capítulo 4. Crear y organizar una colección de documentos › 4.2. Importar archivos

1. Inside the collection, click **Import document** or drag the files from the system file manager onto the collection.
2. Choose one or more supported PDFs, images or audio files and confirm.
3. Wait for it to finish: **Import summary** shows how many were imported, skipped or failed.
4. Importing does not run OCR or transcribe audio (it only saves the **native text** of digital PDFs automatically): for scanned pages, images or audio, continue with **Text**.

### How do I open a document?
Variants: open a document; view a document; go into a document
Source: Capítulo 5. Trabajar con documentos, páginas y archivos › 5.1. Abrir y recorrer un documento

1. In the collection, select the document's card.
2. Move with **Previous page** and **Next page**, or from the side explorer.
3. Zoom in or out with the viewer's zoom controls. If the whole interface looks small, adjust **Settings → Appearance → Zoom**.

### How do I get the text of a scanned PDF?
Variants: text from a scanned pdf; read a scanned pdf; extract text from a scan; search a scanned pdf; make a scanned pdf searchable
Source: Capítulo 18. Ejemplos paso a paso › 18.1. Tengo un PDF escaneado y quiero buscar su contenido

1. Open the PDF, choose the page and open **Text** in the right panel.
2. Click **OCRL** or **OCRH** (or **All pages** to process all pending pages of the PDF). **OCRL** runs on your computer, free and without a key: in Pro it comes with Pro’s AI base; in Lite its package downloads once (67 MiB). In Lite, **OCRH** needs a connection and **GLM-OCR** configured and active in **Settings → Remote APIs**; in Pro it can be local according to **Settings → Engines** and **Local models**.
3. Compare the text with the image and correct names or figures. If a whole paragraph is missing, correct that box in **Layout** instead of typing it by hand.
4. Search for a word; if it does not appear, use **Analysis → INDEX** and search again.

### How do I run OCR on a document?
Variants: recognize text; get text from an image; run ocr; extract text from image
Source: Capítulo 6. Obtener texto de documentos › 6.1. OCR de PDF o imagen

1. Select a PDF or a compatible image and open **Text** in the right panel.
2. Click **OCRL**, which reads on your computer, or **OCRH**; in a multi-page PDF you can also use **All pages**. In Lite, **OCRH** requires **GLM-OCR** in **Settings → Remote APIs**; in Pro, the engine chosen in **Settings → Engines** and downloaded in **Local models**.
3. Read the result against the original page and correct by hand the errors that matter.
4. Convert WebP, TIFF or TIF images to PNG or JPG before recognizing them with GLM-OCR: that provider does not accept those formats.

### How do I transcribe audio?
Variants: transcribe audio; audio to text; stt; speech to text; transcribe a recording
Source: Capítulo 6. Obtener texto de documentos › 6.3. Transcribir audio

1. Open the audio, check that it plays and listen to a fragment.
2. In the **Text** panel, choose **STT** and wait for the transcription. Importing or playing does not start it.
3. Review the text alongside the audio and correct names, dates and speaker turns.
4. To keep it outside EntropIA, copy the editable field to a file of your own: audio has no **Download** menu.

### How do I delete an image?
Variants: delete an image; delete a page; delete active page; remove a page; remove an image
Source: Capítulo 5. Trabajar con documentos, páginas y archivos › 5.6. Eliminar un documento o una página

1. To remove only the open page or file, use **Delete active page** next to that tab's route.
2. To remove the whole document with its files and data, use the bin on its card.
3. Check the name and the confirmation: there is no undo; only an earlier backup lets you recover it.

### How do I add my OpenRouter key?
Variants: openrouter key; openrouter api key; set up openrouter; configure openrouter; add api key
Source: Capítulo 16. Configuración y herramientas generales › 16.1. Configurar proveedores

1. Open **Settings → Remote APIs**, find **OpenRouter** and check that **Use this API** is turned on.
2. Paste the key in **API Key** and click **Test connection**.
3. When the test succeeds, click **Save changes**: testing does not save the key.
4. Keep a **Generative model** and an **Embedding model** that are valid for your account.

### How do I search for a word in my documents?
Variants: find a word; search my documents; look up a word; full text search
Source: Capítulo 7. Buscar información › 7.1. Buscar una palabra o varios términos

1. Type the term in the top-bar search or in **Search**.
2. Open the result and check the fragment in the original document.
3. If newly recognized text does not appear, open **Analysis** in that document, click **INDEX** and search again.
4. Try another spelling or a distinctive part of the phrase if the OCR produced a variant.

### How do I export a document's text?
Variants: export text; download text; copy extracted text; save text as word; export to markdown
Source: Capítulo 6. Obtener texto de documentos › 6.4. Comprobar, copiar y descargar

1. Open the page and expand **Extracted text** above the viewer (images and PDFs with OCR).
2. Use **Copy** or **Download → Markdown / PDF / Word (.docx)**.
3. An audio transcription does not have that menu: copy its editable field manually.
4. To save everything (database and files), use backups: individual downloads do not let you restore EntropIA.

## Common questions

### I imported a document but I don't see any text. What do I do?
Variants: no text after import; imported without text; empty text after importing; document has no text
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. This is normal: importing does not run OCR or transcribe automatically (it only saves the **native text** of digital PDFs); scanned pages and images have no text until you recognize them.
2. Open **Text** and use **OCRL** or **OCRH** for an image or a compatible PDF, or **STT** to turn the audio into text.
3. If the text already exists and you cannot find it, prepare it with **Analysis → INDEX**.

### Recognition mixes up letters and words. How do I fix it?
Variants: recognition errors; wrongly recognized letters; fix misread words; ocr mistakes; ocr errors
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Compare the result with the image and correct what is needed by hand in **Extracted text**.
2. For photos, use PNG or JPG and check that the image is not blurry, skewed or dark.
3. If a whole paragraph or the end of a block is missing, correct that box in **Layout** instead of repeating the OCR.

### OCRH is not available or gives an error. How do I check it?
Variants: ocrh not working; ocrh error; remote recognition error; ocrh unavailable; ocrh fails
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. In Lite, OCRH needs the Internet (**OCRL** does not): check the connection, open **Settings → Remote APIs → GLM-OCR**, verify that **Use this API** is turned on, test the connection and click **Save changes**.
2. In Pro, check the **OCRH mode** in **Settings → Engines**, check the models and `llama-server` in **Local models** and the environment status in **AI dependencies** (or use **OCRL** if you do not have a compatible GPU).
3. Convert WebP, TIFF or TIF images to PNG or JPG before recognizing them with GLM-OCR.

### OpenRouter ran out of credit or does not respond. What do I do?
Variants: openrouter out of credit; openrouter not responding; credit error; openrouter no credits
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Check your OpenRouter account and check that **Use this API** is turned on in **Settings → Remote APIs → OpenRouter**: the key does not mean credit or availability of every model.
2. If you set up the **Vercel AI Gateway** fallback, correction, summaries, entities, triples, schemas and the Chat continue through Vercel; Investigate, the Writing agent and embeddings do not. In Pro you can also set **LLM mode** to **Local** in **Settings → Engines** to use Gemma on your computer without OpenRouter credit.
3. Try again once the problem is resolved.

### The first transcription with AssemblyAI fails. What do I check?
Variants: transcription failed; assemblyai error 401; assemblyai save changes; assemblyai not working
Source: Capítulo 16. Configuración y herramientas generales › 16.1. Configurar proveedores

1. Open **Settings → Remote APIs → AssemblyAI**, check that **Use this API** is turned on and that the key is correct.
2. Click **Test connection** and then **Save changes**: testing does not save the key, and without saving the transcription fails.
3. Try the transcription again with **STT** in **Text**.

### PDFs do not open on my Mac. What do I do?
Variants: pdf does not open on mac; old macos pdf; safari pdf not opening; pdfs not opening on mac
Source: Capítulo 2. Introducción a EntropIA Pro y Lite › 2.1. Qué necesitás para cada tarea

1. The PDF viewer needs Safari 16.4, which comes with **macOS 13.3 Ventura or later**: update the system.
2. On earlier versions PDFs do not open; it is not a problem with your files.
3. After updating, open the document again.

### A document does not show up. How do I find it?
Variants: lost document; document not showing; find a document; missing document
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Open the correct collection and clear the filters.
2. Search by name in **Search documents...** or use the top search.
3. If you deleted it, only an earlier backup lets you recover it.

### A search returns no results. What do I do?
Variants: search with no results; word not found; index text; search not working
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Check that the correct page has recognized text.
2. In **Analysis**, click **INDEX** and try a shorter word or one written differently.
3. Check that you are searching in the correct collection.

### Similar Pages shows no results. What is missing?
Variants: similar pages empty; why are there no similar pages; similar pages not showing; no similar pages
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Check that the page or file has text and that **EMBED** has finished in **Analysis**.
2. In Lite, check the key and that **Use this API** is turned on in **Settings → Remote APIs → OpenRouter**; in Pro, you can use **Local ONNX (BGE-M3)** from **Settings → Engines** (checking the download in **Local models**) or OpenRouter's remote mode.
3. Also prepare the other materials you want to compare: a single page with embeddings is not enough.

### My batch was paused. How do I resume it?
Variants: paused batch; resume a batch; batch stopped; continue a batch
Source: Capítulo 14. Procesamiento por lotes › Capítulo 14. Procesamiento por lotes

1. Open **Laboratory → Batches** and go to **Active and recovered batches → View detail**.
2. Review pending, interrupted and failed items before continuing.
3. Use **Resume** when the status allows it; when you reopen the app, the recovery notice offers **Keep paused** or **Resume**.

### How do I back up everything?
Variants: backup; back up entropia; make a backup; save a copy of everything; bakup
Source: Capítulo 17. Exportar, descargar y respaldar › 17.3. Copias de seguridad

1. Open **Settings → Backups** and in **Backup folder** click **Choose folder** (ideally on another drive).
2. Choose the **Automatic backup** and how many to keep in **Backups to keep**.
3. Click **Back up now**; when it finishes, **Backup saved in** is shown with the path.
4. There is no button to restore: you copy it back by hand with EntropIA closed.

### How do I connect Zotero to EntropIA?
Variants: connect zotero; zotero connection; link zotero; set up zotero
Source: Capítulo 12. Zotero y Biblioteca › 12.1. Conectar Zotero

1. Open Zotero and turn on **Allow other applications on this computer to communicate with Zotero** in **Edit → Settings → Advanced**.
2. In EntropIA, create or open a manuscript in **Writing**, show the research panel and choose **Zotero**.
3. When Zotero responds, the tab shows the references and enables **Refresh**.

### Zotero does not appear in Writing. What do I check?
Variants: zotero not showing; writing without zotero; allow zotero communication; zotero missing in writing
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Open Zotero and enable **Allow other applications on this computer to communicate with Zotero** in **Edit → Settings → Advanced**.
2. Go back to **Writing → Zotero** and use **Refresh** if available.
3. If you opened Zotero afterwards, switch to another panel tab and back to **Zotero** to check the connection.

### My annotations do not reach Zotero. What is missing?
Variants: annotations not syncing; zotero write permission; verify zotero key; annotations not in zotero
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Read the notice in the **Annotations** panel.
2. You need a Web API key with write permission on the personal library: check it in **Settings → Remote APIs → Zotero → Verify key**, from the same account you have open in Zotero. Groups cannot be annotated.
3. Offline they stay **Pending**; click **Sync with Zotero** when the connection is back.

### I registered in the cloud but it does not sync. What do I do?
Variants: registered but not syncing; sign in to sync; can't sync; sync not working
Source: Capítulo 15. Sincronización y nube › 15.1. Iniciar sesión y sincronizar

1. After **Register account**, click **Sign in**: registering does not start sync.
2. Use **Sync now** or turn on **Automatic sync** with an interval in minutes.
3. Check the bottom indicator, the connection and the session in **Settings → Sync**; do not delete data as a test.
4. If collections or photos are missing, choose **Everything** under **What do you want to sync?** and confirm, while connected; your other computers adopt it on their next sync. The default, **Writings only**, syncs just the Writing documents.
5. If you run out of cloud space, with **Writings only** use **Free up cloud space**: it removes collections, photos and files from the cloud, not from your computers. If you later choose **Everything**, they are uploaded again.

### Internet Archive says restricted or the download was cut off. What do I do?
Variants: archive restricted; archive download cut off; resume archive import; internet archive download failed
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. If it says **restricted**, **encrypted** or **private**, Internet Archive does not allow downloading it: look for another edition or an available derivative.
2. If it was cut off, open the Internet Archive dialog again and use **Imports in progress → Resume import** (or **Continue the queue** if you were importing a whole search in batches).
3. Importing does not run OCR: afterwards use **OCRL**, **OCRH** or a batch.

### I can't find Download in a transcription. How do I save it?
Variants: download transcription; save transcription; copy transcription; export transcription
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. That menu only exists for OCR of images and PDFs in **Extracted text** above the viewer.
2. Select and manually copy the text from the transcription's editable field to a file of your own.
3. Also keep the original audio.

### OCRC changed my text without asking. How do I go back?
Variants: restore original text; automatic correction; undo correction; revert ocr correction
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. That is how it works: **OCRC** applies the correction when it finishes, without asking for approval.
2. In **Extracted text** above the viewer, use **Restore original OCR** to go back to the previous text.
3. If you edited the text by hand after correcting, keep a separate copy of what you want to preserve.

### Save changes fails after pasting a key. What do I check?
Variants: key not saving; error saving key; prompt validation; can't save settings
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Read the message and the indicated tab: **Prompts**, **Model Params**, **RAG Params**, **Agent** and **Help** are also validated.
2. If saving takes you to another tab, correct the indicated parameter.
3. Try again after correcting.

### Analyze selection is disabled in Batches. What is missing?
Variants: analyze selection blocked; batch button disabled; missing key for the batch; analyse selection greyed out
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Choose at least one collection and one operation.
2. In Lite, if you ticked **Embeddings**, **Entities**, **Triples**, **OCR correction**, **Summaries** or a custom schema, first save the key and turn on **Use this API** in **Settings → Remote APIs → OpenRouter**. In Pro, **Embeddings**, **Entities**, **Triples** and **Summaries** can run locally according to **Settings → Engines** (OpenRouter is only required for operations in remote mode and for batch **OCR correction**).
3. Also check that there is text: without text, those operations wait for the OCR.

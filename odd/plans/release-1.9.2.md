# Release 1.9.2

## Part 1 — Release notes (draft for the GitHub release body)

## Español

Esta versión acelera el OCR con análisis de diseño de página (OCRL y OCRH local), lee los PDF con Z.ai en tramos de hasta 100 páginas y deja que el chat de Ayuda importe archivos por su ruta.

**No agrega migraciones.** Un equipo con 1.9.1 sigue sincronizando con uno que tenga 1.9.2.

### Pro

- **El modelo de diseño de página queda cargado.** PP-DocLayoutV3 corre en un único proceso que atiende página tras página, en lugar de cargarse de nuevo para cada una. En una página de prueba, el paso de diseño bajó de unos 12 s a unos 2,4 s. OCRL y GLM-OCR local usan el mismo proceso. Si no arranca o falla, la página se lee como antes.
- **Diseño de página en la GPU.** Con una placa NVIDIA y el runtime CUDA, el modelo de diseño corre en la GPU: entre 0,1 y 0,3 s por página en una RTX 4060 Laptop, contra 2,6 a 4,8 s en el procesador. Si la GPU no puede, vuelve solo al procesador.
- **OCRL más rápido y más fiel.** Menos pasos por página (sin clasificar la orientación de cada recuadro, sin releer la página entera para encontrar líneas sueltas). Ahora conserva el texto de encabezados y pies de página, y las líneas rescatadas fuera de los recuadros van en su columna, no en la de al lado.
- **Descargas que se retoman.** Los modelos de embeddings, el reranker y Parakeet reintentan y siguen desde donde se cortaron, como el resto de los modelos.
- **Microsoft Store.** Se borra el runtime de Python viejo que las instalaciones de la Store anteriores a 1.9.1 dejaban en su caché (varios GB).
- **Historial de procesos.** El GLM-OCR local figura con su nombre, no como «paddle».

### Pro y Lite

- **Z.ai lee los PDF por tramos.** Cuando se encola el OCR de varias páginas seguidas de un PDF importado y van a GLM-OCR remoto, se manda un solo pedido por cada tramo de hasta 100 páginas en lugar de uno por página. Cada página guarda su propio texto y diseño. Las páginas que no se pidieron, que tienen texto propio o que se editaron después de importar no se mandan. Si un tramo falla, sus páginas se leen de a una, como antes.
- **El chat de Ayuda importa archivos.** Si escribís la ruta completa de un PDF, una imagen o un audio (en cualquier carpeta), el chat lo importa a la colección que digas, después de que lo apruebes en la app. También usa las herramientas en lugar de explicarte cómo hacerlo a mano. Los asistentes externos siguen limitados a las carpetas de entrada habilitadas.
- **Historial del chat de Ayuda.** Aprobar un cambio durante la primera pregunta de una conversación ya no muestra «No se pudo cargar el historial», y al reabrir la conversación la línea «Aprobaste…» queda entre la pregunta y la respuesta.
- **Seguridad.** curve25519-dalek pasa a 5.1.0 (RUSTSEC-2026-0620).
- **Documentación.** El manual de uso y la documentación en español quedan alineados con la versión 1.9.

## English

This release speeds up OCR with page layout analysis (OCRL and local OCRH), reads PDFs with Z.ai in windows of up to 100 pages, and lets the Help chat import files by path.

**No migrations.** A machine on 1.9.1 keeps syncing with one on 1.9.2.

### Pro

- **The page layout model stays loaded.** PP-DocLayoutV3 runs in one process that serves page after page instead of loading again for each one. On a test page the layout step went from about 12 s to about 2.4 s. OCRL and local GLM-OCR share the process. If it cannot start or fails, the page is read as before.
- **Page layout on the GPU.** With an NVIDIA card and the CUDA runtime, the layout model runs on the GPU: 0.1 to 0.3 s a page on an RTX 4060 Laptop, against 2.6 to 4.8 s on the processor. If the GPU cannot, it falls back to the processor on its own.
- **Faster, more faithful OCRL.** Fewer steps per page (no orientation classification for each box, no second read of the whole page to find stray lines). It now keeps the text of headers and footers, and lines rescued outside the boxes land in their own column, not the next one.
- **Downloads that resume.** The embedding models, the reranker and Parakeet retry and continue from where they were cut, like the other models.
- **Microsoft Store.** The old Python runtime that Store installs before 1.9.1 left in their cache (several GB) is deleted.
- **Process history.** Local GLM-OCR shows under its own name, not as "paddle".

### Pro and Lite

- **Z.ai reads PDFs in windows.** When OCR is queued for several consecutive pages of an imported PDF and they go to remote GLM-OCR, one request is sent for each window of up to 100 pages instead of one per page. Each page keeps its own text and layout. Pages nobody asked for, pages with their own text and pages edited after import are not sent. When a window fails, its pages are read one by one, as before.
- **The Help chat imports files.** When you write the full path of a PDF, image or audio file (in any folder), the chat imports it into the collection you name, after you approve it in the app. It also uses its tools instead of explaining how to do it by hand. External assistants stay limited to the enabled input folders.
- **Help chat history.** Approving a change during the first question of a conversation no longer shows "No se pudo cargar el historial", and a reopened conversation shows the "Aprobaste…" line between the question and the answer.
- **Security.** curve25519-dalek moves to 5.1.0 (RUSTSEC-2026-0620).
- **Documentation.** The Spanish user manual and documentation are aligned with version 1.9.

---

## Part 2 — Release checklist

- [x] Version bump — `pnpm version:bump 1.9.2`; `pnpm version:check` passes (Store 1.9.2.0). `Cargo.lock` carries only the version line (the local entropia-agent patch stays out).
- [x] `cargo audit`: no vulnerabilities (9 allowed warnings: unmaintained, unsound or yanked crates, as in 1.9.1).
- [x] No migration: the last one is still `0066_transcription_versions.sql` (1.8.7).
- [x] Runtime packs unchanged since v1.9.1: GPU layout uses the `paddlepaddle-gpu` the CUDA packs already carry; the new scripts (`layout_server.py`, `layout_settings.py`) ship as app resources. The same four packs are reused.
- [ ] Runtime bootstrap for **app_version 1.9.2**, all four entries in production (Publish Runtime Bootstrap, one run per pack):
  - CPU `2026.11.10` Windows (build run 44877086448) and Linux (44877088996)
  - CUDA `2026.11.24-cuda129` Windows (45526407341) and Linux (45469847198)

  `check-runtime-bootstrap.mjs --app-version 1.9.2` passes on both platforms.
- [ ] PR to main, CI green, merge.
- [ ] Push tag `v1.9.2` on main; release run passes with all assets.
- [ ] Release published: «EntropIA Pro & Lite v1.9.2», Part 1 as the body.
- [ ] Pro Store MSIX 1.9.2.0 built with `build-pro-store-msix.ps1` from the release MSI; Lite MSIX 1.9.2.0 from the release run. The Store version is set by hand.
- [ ] Upload Pro and Lite MSIX 1.9.2.0 to Partner Center with their release notes.

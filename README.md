# EntropIA — Pro & Lite (monorepo unificado)

**English:** [README.en.md](./README.en.md) · **Português:** [README.pt.md](./README.pt.md) · **Français:** [README.fr.md](./README.fr.md)

Un solo código fuente que produce **dos variantes** de la aplicación de escritorio para investigación con corpus documentales: **EntropIA Pro** (IA local y remota) y **EntropIA Lite** (remota, mediante APIs, salvo el OCR ligero, que corre en el equipo). Ambas se compilan desde el mismo árbol y la variante se define en tiempo de compilación. Está diseñada para investigadoras, investigadores y equipos que organizan, procesan, analizan y escriben a partir de colecciones de imágenes, PDF y audio.

EntropIA organiza colecciones, procesa imágenes, PDF y audio, y enriquece los resultados con OCR, transcripción, búsqueda, embeddings, entidades y triples semánticos.

## Las dos variantes

| Aspecto | **EntropIA Pro** | **EntropIA Lite** |
| --- | --- | --- |
| **OCR** | OCRL local con `PP-DocLayoutV3` + `PP-OCRv5 Latin`, incluido en la base de IA, o, a elección, el motor de Lite (`PP-DocLayoutV4` + `PP-OCRv6 Tiny`, paquete de 67 MiB que se descarga una vez) (Light) + `PaddleOCR-VL` (Python o `1.6 GGUF` en GPU), `GLM-OCR` local (GPU NVIDIA, AMD, Intel o Apple) o `GLM-OCR` remoto (High); corrector visual local `Qwen3-VL` | OCRL local con `PP-DocLayoutV4` + `PP-OCRv6 Tiny`, paquete de 67 MiB que se descarga una vez (Light) + `GLM-OCR` remoto (High) |
| **Transcripción** | `Parakeet TDT` o `faster-whisper` locales (diarización opcional con `Sortformer`) + `AssemblyAI` | `AssemblyAI` |
| **LLM / NER / RAG** | `Gemma 4` local (`gemma-4-E2B-it-Q4_K_M.gguf`, CPU o GPU vía `llama-server`) + OpenRouter (`openai/gpt-6-luna` por defecto; `google/gemini-2.5-flash-lite` para corrección OCR); `spaCy` local para NER (`es_core_news_md`); reranker local `bge-reranker-v2-m3` (ONNX) | OpenRouter (`openai/gpt-6-luna` por defecto; `google/gemini-2.5-flash-lite` para corrección OCR; reranker `cohere/rerank-4-fast`) o un servidor propio compatible con OpenAI; Vercel AI Gateway como respaldo opcional |
| **Embeddings** | `BGE-M3` local (ONNX) + OpenRouter (`baai/bge-m3`) | OpenRouter (`baai/bge-m3`) |
| **Runtime ML nativo** | Sí (se descarga automáticamente al iniciar; pack CUDA opcional para GPU NVIDIA ≥ 8 GB de VRAM) | No |
| **Instaladores** | Windows: NSIS + MSI (GitHub) · MSIX (Store, script local) · Linux: DEB (GitHub) | Windows: NSIS + MSI (GitHub) · MSIX (Store) · macOS: DMG universal (GitHub) · Linux: DEB (GitHub) |
| **Identificador Tauri** | `com.entropia.pro.desktop` | `com.entropia.lite` |
| **Identidad MSIX de Store** | `CONICET.EntropIAPro` | `CONICET.EntropIALite` |
| **Compilación** | `--features local-ml` + `VITE_LOCAL_ML=1` | features lean por defecto + `VITE_LOCAL_ML=0` |

**Pro** ejecuta IA en el equipo por defecto (*offline-first*) y permite habilitar proveedores remotos desde Configuración; los modos `auto` aplican respaldo donde corresponde. **Lite** usa proveedores remotos (OpenRouter, AssemblyAI y GLM-OCR, con Vercel AI Gateway como respaldo opcional de OpenRouter), salvo OCRL, que lee en el equipo con un paquete que se descarga una sola vez y con consentimiento (67 MiB): sin modelos en el instalador ni runtime de Python, instalador reducido y distribución por Microsoft Store.

## Guía rápida

- **Manual de usuario:** [Manual de usuario](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html) — guía completa de uso de Lite y Pro en español y [en inglés](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.en.html). Dentro de la aplicación, el chat de ayuda responde a partir de ese mismo manual.
- **EntropIA Pro:** Windows x64 (`.exe` NSIS y `.msi`) y Linux x64 para Ubuntu 22.04 o posterior (`.deb`). En ambos sistemas, el runtime local de IA se descarga automáticamente al iniciar —un aviso muestra el progreso y permite pausar o reintentar— y luego se instalan las dependencias de IA desde su wheelhouse local. En equipos con GPU NVIDIA (≥ 8 GB de VRAM) puede utilizarse el pack CUDA opcional. Disponibles en [Releases del repositorio](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
- **EntropIA Lite:** Windows x64 en [Microsoft Store](https://apps.microsoft.com/detail/9N328K9L95JD) o `.exe`/`.msi`; macOS (Apple Silicon e Intel) en `.dmg` universal; Linux x64 (Ubuntu 22.04 o posterior) en `.deb`. Todos disponibles en [Releases del repositorio](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
  - **macOS:** requiere **macOS 13.3 Ventura o posterior** (la aplicación usa el motor del sistema y el visor de PDF requiere el de Safari 16.4 o superior). El `.dmg` lleva firma ad-hoc y no está notarizado por Apple. En la primera apertura, abrir **Configuración del Sistema → Privacidad y seguridad** y seleccionar **Abrir de todos modos**.
  - **Linux:** las claves de API se guardan en el llavero del sistema (`gnome-keyring` o `KWallet`). Ubuntu de escritorio lo incluye por defecto; en instalaciones mínimas, es necesario instalar `gnome-keyring` y configurar un llavero predeterminado.
- **Instaladores de Windows en GitHub (`.exe`/`.msi`, Pro y Lite):** se distribuyen sin firma Authenticode. Windows SmartScreen muestra «Windows protegió tu PC»: seleccionar **Más información → Ejecutar de todos modos**. Algunos antivirus pueden demorar o bloquear la primera ejecución. Para Lite, la versión de Microsoft Store sí cuenta con firma de la tienda y evita esos avisos. Detalles en [CODE_SIGNING.md](./CODE_SIGNING.md).

## Desarrollo

### Requisitos

- Node.js 22+ y pnpm 9
- Rust 1.94.0 (fijado en `rust-toolchain.toml`) y toolchain MSVC en Windows

### Instalación

```bash
git clone git@github.com:HumaLab/EntropIA-Pro-Lite.git
cd EntropIA-Pro-Lite
pnpm install --frozen-lockfile
```

### Manual de usuario

Las fuentes del manual (Markdown en español `*.md` e inglés `*.en.md`, además del generador) se encuentran en `manual/` y se publican automáticamente en GitHub Pages mediante `.github/workflows/manual-pages.yml`. Para generarlo localmente:

```bash
python manual/manual-usuario/build_html.py --out _site
```

(Requiere `pip install -r manual/manual-usuario/requirements.txt`.)

### Ejecutar y compilar cada variante

Los comandos de Tauri se ejecutan desde **`apps/desktop/`** (o desde la raíz usando `pnpm --filter @entropia-pro/desktop exec tauri ...`), ya que el CLI de Tauri está instalado en el workspace de escritorio. La variante se define mediante tres elementos: el feature de Cargo (`local-ml` explícito para Pro; default lean para Lite), la variable de frontend `VITE_LOCAL_ML` y, en Lite, el archivo de configuración `tauri.lite.conf.json`.

> [!WARNING]
> **Perfil de desarrollo (`ENTROPIA_DEV_PROFILE`):** `tauri dev` abre por defecto el mismo archivo compartido (`com.entropia.shared`) que la aplicación instalada y accede a su sesión de sincronización en el llavero del sistema. Antes de probar migraciones o cambios de datos en desarrollo, definir `ENTROPIA_DEV_PROFILE=<nombre>` para aislar los datos y desactivar la sincronización. Ver la guía completa en [CONTRIBUTING.md](./CONTRIBUTING.md).

**EntropIA Pro** (compila MNN desde el código fuente en la primera ejecución; en Windows toma alrededor de 30 minutos):

```powershell
# 1. Solo para generar instaladores: compilar el conector sidecar para el target actual
node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-pc-windows-msvc --variant pro

# 2. Ejecutar o compilar desde apps/desktop
cd apps/desktop
$env:VITE_LOCAL_ML='1'
pnpm exec tauri dev   --features local-ml
pnpm exec tauri build --features local-ml --config src-tauri/tauri.connector.pro.conf.json --bundles nsis,msi
```

En Linux x64, para construir el `.deb` de Pro es necesario ejecutar primero `bash scripts/fetch-pdfium.sh linux-x64` y `node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-unknown-linux-gnu --variant pro`, y luego compilar con `--config src-tauri/tauri.pro.linux.conf.json --config src-tauri/tauri.connector.pro.conf.json --features local-ml --bundles deb`.

**EntropIA Lite** (variante lean; también compila MNN, que usa OCRL):

```powershell
# 1. Solo para generar instaladores: compilar el conector sidecar para el target actual
node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-pc-windows-msvc

# 2. Ejecutar o compilar desde apps/desktop
cd apps/desktop
$env:VITE_LOCAL_ML='0'
pnpm exec tauri dev   --config src-tauri/tauri.lite.conf.json
pnpm exec tauri build --config src-tauri/tauri.lite.conf.json --config src-tauri/tauri.lite.windows.conf.json --config src-tauri/tauri.connector.conf.json --bundles nsis,msi
```

Consideraciones clave de compilación y desarrollo:

- **Conector MCP en instaladores:** la configuración base no incluye `entropia-agent-connector`. Todo instalador debe compilar antes el sidecar con `node apps/desktop/scripts/build-agent-connector.mjs --target <triple>` (agregando `--variant pro` en Pro) y pasar `--config src-tauri/tauri.connector.conf.json` (Lite) o `--config src-tauri/tauri.connector.pro.conf.json` (Pro). Sin este paso, los asistentes externos no pueden conectarse.
- **Overlay de Windows en Lite:** `tauri.lite.windows.conf.json` excluye de los instaladores de Windows los recursos exclusivos de Pro (`uv`, modelos, `runtime-pack`, scripts de Python). Sin ese archivo el instalador compila, pero ocupa alrededor de 100 MB adicionales.
- **Invocación de Tauri:** utilizar siempre **`pnpm exec tauri`** (y no `pnpm tauri … -- …`), porque pnpm consume el primer `--` y altera el reenvío de argumentos a Cargo.
- **Desarrollo junto a `EntropIA-Agent`:** por defecto no se vigila ningún repositorio hermano. Para activar recarga en caliente sobre un checkout local de `EntropIA-Agent`, ejecutar `pnpm exec tauri dev --config '{"build":{"additionalWatchFolders":["../../../../EntropIA-Agent/src"]}}'` (rutas relativas a `apps/desktop/src-tauri`).
- **Features de Cargo:** Lite es la configuración lean por defecto; no pasar `--features local-ml` junto a `tauri.lite.conf.json`.
- **Variable `VITE_LOCAL_ML`:** en PowerShell `$env:VITE_LOCAL_ML` **persiste durante toda la sesión**; es necesario actualizarlo en cada cambio de variante o abrir una terminal nueva. En bash se antepone al comando (`VITE_LOCAL_ML=0 pnpm exec tauri …`).
- **Archivo compartido:** Lite usa `com.entropia.lite` y Pro usa `com.entropia.pro.desktop` (instalaciones, accesos y desinstaladores separados), pero **ambas abren el mismo archivo** en `com.entropia.shared` (ver `src-tauri/src/path_utils.rs`). No deben abrirse simultáneamente.
- **Paquete MSIX de Lite:** `tauri build` genera `.exe` (NSIS) y `.msi`; el `.msix` para Microsoft Store se produce mediante el script de reempaquetado (ver *Release e instaladores*).
- **Variables de bootstrap en Pro:** con el `runtime-pack` fixture del repositorio, una compilación de release de **Pro** (`--features local-ml`) para Windows o Linux requiere definir `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID` y `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64` con los valores de [`.github/workflows/release.yml`](./.github/workflows/release.yml). **Lite no requiere ninguna** (sin `local-ml` la verificación de `build.rs` no se ejecuta), y `tauri dev` tampoco las requiere.

### Validación

```bash
pnpm lint                                                       # todo el workspace (0 warnings)
pnpm format:check                                               # formato de código fuente
pnpm typecheck                                                  # workspace y frontend desktop Pro
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop typecheck   # frontend desktop Lite
pnpm test                                                       # workspace y tests desktop Pro
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop test        # tests desktop Lite
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --features local-ml  # Pro (Rust)
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml                      # Lite (Rust)
```

## Capacidades

Ambas variantes cubren los mismos flujos principales de investigación; la diferencia radica en los motores de inferencia (locales y remotos en Pro frente a remotos en Lite, salvo OCRL, que es local en ambas) y en las pantallas de gestión de modelos y dependencias locales exclusivas de Pro.

- **Inicio:** vista de arranque con actividad reciente retomable, estado del corpus (OCR, embeddings, pendientes) y accesos rápidos a Colecciones, Chat, Investigación y Escritura. Un archivo nuevo incluye tres colecciones de ejemplo ya analizadas que no se sincronizan.
- **Organización de corpus:** colecciones, ítems y assets locales persistidos en SQLite.
- **Ingesta y exportación:** imágenes, PDF (conservando el texto nativo al importar) y audio; importación desde Internet Archive (búsqueda, colección o enlace, con filtro por tipo de archivo, registros completos y colas por tandas con verificación, deduplicación y reanudación); exportación de una colección a JSON (documentos, textos, notas, entidades, layout) y de su texto a TXT, Markdown, PDF, Word o CSV.
- **OCR Light y OCR High:** persistencia de layout; OCRL local en ambas variantes: en Lite, `PP-DocLayoutV4` + `PP-OCRv6 Tiny`; en Pro arranca con `PP-DocLayoutV3` (umbral configurable, `0.4` por defecto) + `PP-OCRv5 Latin`, y el motor de Lite se puede elegir en Motores; elección entre OCRL y OCRH en lotes y, en Lite, también para la Biblioteca (en Pro la lee OCRL); `PaddleOCR-VL` (Python o `1.6 GGUF` en GPU vía `llama-server`) y `GLM-OCR` local o remoto en OCRH, corrección visual local con `Qwen3-VL`, corrección manual de cajas con reconocimiento por OCRL y seguimiento de procedencia para detectar desajustes entre imagen, layout y texto.
- **Transcripción de audio:** motores locales (`Parakeet TDT`, `faster-whisper`, diarización opcional con `Sortformer`) o `AssemblyAI`, renombrado de hablantes, historial de versiones de transcripción (`Versiones anteriores`) y protección contra sobrescritura accidental de textos o transcripciones editadas manualmente.
- **Corrección, resumen y extracción semántica:** asistidos por LLM, con contexto de proyecto por colección compartido entre el chat, la investigación, la corrección y el agente de redacción.
- **Entidades, triples y búsqueda:** entidades con alias globales y sugerencias de unificación, triples con oración de origen, NER, FTS y embeddings por documento (RAG).
- **Procesamiento por lotes:** OCR (opcionalmente sobre páginas con texto nativo), embeddings, entidades, triples, corrección OCR, resúmenes por página y extracción con esquemas propios (exportable a CSV) en segundo plano, con prioridades, flujos guardados, reintentos por elemento y reanudación tras cierres o interrupciones.
- **Notas, anotaciones y edición manual:** las entidades y triples se pueden crear, editar y eliminar manualmente.
- **Trazabilidad y auditoría:** estado por proceso en cada documento (indexado, embeddings, NER, triples) e historial de procesos auditable (herramienta, modelo, versiones y huellas SHA-256), exportable a JSON.
- **Versiones de imagen:** historial de imágenes editadas con selección de la versión activa y revisión de mantenimiento para reparar inconsistencias con su layout.
- **Grafo 3D y análisis léxico:** grafo 3D configurable de relaciones (triples) con salto al pasaje resaltado y exportación a GEXF para Gephi; frases frecuentes, colocaciones G² y árbol de palabras por colección.
- **Chat de investigación:** consultas sobre el corpus, la Biblioteca o ambos, con título automático en conversaciones nuevas y citas interactivas que abren el fragmento referenciado.
- **Investigación por etapas (agente):** selección de modelo, alcance configurable (colecciones y/o Biblioteca), control de presupuesto e informe final con fuentes verificables.
- **Biblioteca (Zotero):** sincronización de bibliotecas de Zotero (catálogo, texto de PDF y capturas web, búsqueda híbrida por texto y significado), anotaciones sincronizables con la Web API de Zotero, vista por obra y reprocesamiento de texto dañado con costo estimado.
- **Navegador integrado:** navegador web integrado en Pro y Lite en todas las plataformas, con pestañas, captura de páginas completas o selecciones de texto y copia directa a colecciones o a Zotero.
- **Escritura:** editor de manuscritos con esquema, panel de investigación y citas ancladas al corpus, a pasajes de la Biblioteca o a Zotero local (estilos CSL); agente de redacción que nunca sobreescribe sin aprobación; historial de versiones con restauración completa o por apartado; sincronización, manuscritos compartidos entre cuentas, envío al blog de `hlab.com.ar` y exportación a Markdown, HTML o Word con notas al pie y bibliografía.
- **Interfaz y apariencia:** pestañas estilo navegador (hasta 4), vista dividida de dos paneles, grilla con paginación keyset y miniaturas bajo demanda, árbol lateral paginado, selector **«Usar esta API»** por proveedor (permite desactivar un proveedor sin borrar su clave), temas visuales (oscuro, cálido, claro, Lite, Papel, Bosque y Vibrante), niveles de contraste, presets tipográficos y zoom de interfaz (75 %–125 % o `Ctrl +/-/0`).
- **Sincronización, respaldos y mantenimiento:** sincronización entre dispositivos (identificadores deterministas para convergencia sin duplicados, incluyendo manuscritos, investigaciones terminadas y resultados derivados de Biblioteca cuando el servidor anuncia la capacidad); copias de seguridad manuales o programadas (diarias/semanales) reteniendo las últimas *N*; migraciones aplicadas en Rust al iniciar, auditoría de triggers y vistas, y compactación al cerrar.
- **Aviso de actualización (Windows, instalación desde Microsoft Store):** detecta si hay una versión más nueva publicada en Microsoft Store y abre la ficha correspondiente sin descargar ni instalar por cuenta propia.
- **Asistentes externos por MCP (24 herramientas):** integración con Claude Code, Codex, OpenCode, Pi u otros clientes MCP con configuración en un clic, diagnóstico `--check`, conector incluido en cada instalador, transporte local (loopback y, en Windows, named pipe del usuario) y aprobación explícita en la aplicación para toda operación que genere gasto, importe, reemplace texto o elimine datos. Ver [integrations/agents/README.es.md](./integrations/agents/README.es.md).
- **Chat de ayuda dentro de la aplicación:** responde a partir del manual integrado, incluye respuestas locales deterministas para preguntas frecuentes, diagnóstico opcional saneado y acceso a herramientas MCP con aprobación del usuario.

## Cómo funciona el flag de variante

La unificación sigue un patrón *strangler* sobre el código de Pro: la inferencia local reside detrás del feature de Cargo `local-ml` (con el sub-feature `paddle-ocr` para PP-OCRv5 y PaddleOCR-VL), salvo OCRL, que ambas variantes compilan con MNN. El frontend lo refleja con `VITE_LOCAL_ML`.

- **`cargo build --features local-ml`** compila **Pro** (motores locales y remotos).
- **`cargo build` (por defecto)** compila la variante lean **Lite** (remota, salvo OCRL, que usa MNN/`ocr-rs`), omitiendo `ort`/ONNX Runtime, `llama-cpp-2`, `tokenizers`, `parakeet-rs` y la descarga del runtime firmado.
- El **frontend** lee `VITE_LOCAL_ML`: en Lite oculta la pestaña de Dependencias, los avisos de runtime y la configuración de los modelos locales exclusivos de Pro, y muestra la marca «EntropIA Lite».
- La **lista de comandos Tauri es idéntica** en ambas variantes; solo cambia la implementación interna (en Lite los comandos exclusivos de IA local devuelven respuestas saludables o no-op).

En cada push o pull request, CI ejecuta `pnpm lint`, `pnpm format:check`, `pnpm typecheck` y `pnpm test` sobre el workspace con el frontend Pro, además del typecheck y los tests de escritorio con `VITE_LOCAL_ML=0`, el `runtime-pack-smoke` junto con las pruebas unitarias de scripts Python, la compilación del frontend Pro y la auditoría bloqueante de dependencias (`pnpm audit --prod --audit-level high` y `cargo audit`). Tanto ESLint como `svelte-check` fallan ante cualquier advertencia. Cuando se modifican archivos relevantes de Rust o Tauri, se ejecutan el contrato de features en Windows (compilación, `clippy` y tests de Pro), el job `rust-lite-linux` (`rustfmt`, `clippy` y `cargo test`), el job `rust-pro-linux` (`clippy --features local-ml`), la matriz de pruebas del `agent-connector` en los tres sistemas operativos (Linux, Windows y macOS) y el reporte `rust-quality-report` (incluyendo suites Pester y verificación de formato/clippy). El workflow **Verify Binaries** (job `Verify binary provenance`) comprueba que cada binario registrado en el repositorio coincida con `apps/desktop/src-tauri/binary-provenance.json` y sus fuentes upstream.

## Release e instaladores

**Pro — instalador liviano y descarga al iniciar.** El runtime completo de IA (~2,2 GB en CPU y superior con CUDA) supera el límite de 2 GiB de NSIS y WiX en Windows. Por ello, el instalador incluye un fixture mínimo de `runtime-pack` y la aplicación descarga el runtime real al iniciar por primera vez (fuera de desarrollo y pruebas) desde una fuente remota firmada con Ed25519, en partes reanudables, verificando firma y SHA-256 antes de confiar en el archivo. El aviso del runtime muestra el avance y permite pausar o reintentar; al finalizar, las dependencias de IA se instalan automáticamente desde su wheelhouse offline. En Windows y Linux, `build.rs` falla cerrado si una compilación de release de Pro (`local-ml`) embebe el fixture sin los metadatos de bootstrap incorporados; Lite no descarga runtime y no ejecuta esa verificación.

Flujo de release de Pro:

1. **Build Runtime Pack** admite **4 plataformas**: `windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` y `linux-x86_64-cuda`. Genera un `runtime-pack` fresco y lo sube como artefacto `runtime-archive` (para `windows-x86_64`) o `runtime-archive-<platform>` (para las otras tres plataformas).
2. **Publish Runtime Bootstrap** recibe el `runtime_pack_run_id` correspondiente, divide el archivo por debajo del límite de 2 GiB por asset, sube las partes al tag `runtime-bootstrap` y publica el `manifest.json` firmado con Ed25519.
3. Al hacer push del tag `v*`, el workflow **Release** compila NSIS + MSI en Windows y el `.deb` de Pro en Linux con la URL del manifiesto y la clave pública incorporadas en el binario. Antes de compilar, verifica que el manifiesto firmado contenga una entrada exacta para la versión y plataforma (`apps/desktop/scripts/check-runtime-bootstrap.mjs`) y detiene la compilación si falta.

Los detalles de ensamblado, pruebas smoke y mantenimiento del runtime se documentan en [`apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md`](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md).

La versión del proyecto tiene una única fuente de verdad en `apps/desktop/package.json`. Para actualizarla, ejecutar `pnpm version:bump x.y.z` (actualiza `Cargo.toml`, `Cargo.lock`, configuraciones de Tauri, manifiestos del runtime y empaquetado MSIX) y validar con `pnpm version:check`.

**Lite — instaladores en GitHub y MSIX para Microsoft Store.** El job `build-lite` de **Release** compila la variante lean con `--bundles nsis,msi` (incluyendo el conector sidecar) y `attach-lite-installers` adjunta el `.exe` (NSIS) y el `.msi` al release de GitHub. En paralelo, `repack-store-msix.ps1` toma el ejecutable compilado (`-ExePath`), `pdfium.dll` (`-PdfiumPath`) y `entropia-agent-connector.exe` (`-ConnectorPath`) para reempaquetar el MSIX base capturado (`apps/desktop/src-tauri/msix/`), aplicando la identidad `CONICET.EntropIALite` y la versión correspondiente. El `.msix` sin firmar (Microsoft Store aplica la firma al publicarlo) queda como artefacto de Actions para Partner Center, no como asset público del release.

**Pro — MSIX para Microsoft Store (script local, sin CI).** `apps/desktop/src-tauri/scripts/build-pro-store-msix.ps1` genera un `.msix` sin firmar a partir del MSI de release (manifiesto generado desde cero, sin base capturada); la identidad de Partner Center se recibe por parámetro y Microsoft Store firma el paquete al publicarlo. Detalles en [`apps/desktop/src-tauri/msix/README.md`](./apps/desktop/src-tauri/msix/README.md).

**Lite — macOS y Linux.** El job `lite-unix` de **Release** invoca a **Lite preview** (`lite-preview.yml`), que construye el `.dmg` universal y el `.deb`, y verifica que la aplicación arranque correctamente en Ubuntu 22.04, Ubuntu 24.04 y macOS (arm64 e Intel). El job `attach-lite-unix` solo adjunta esos instaladores si todas las pruebas de arranque resultan exitosas. El `.dmg` utiliza firma ad-hoc sin notarización. **Lite preview** también puede ejecutarse manualmente para obtener instaladores de prueba sin publicar un release.

- Para probar **únicamente** el MSIX de Lite sin compilar Pro: ejecutar el workflow **Release** con `lite_only=true` (`gh workflow run release.yml -f lite_only=true`).
- El MSIX base solo se vuelve a capturar (VM Hyper-V, proceso manual) si cambia la estructura del paquete (assets o capacidades); los releases habituales solo reemplazan el ejecutable y actualizan la versión.

## Documentación útil

| Categoría | Documento | Contenido |
| --- | --- | --- |
| **Índice y uso** | [Índice de documentación](./DOCUMENTACION.md) | Mapa completo de toda la documentación en español del repositorio. |
| | [Manual de uso](./Manual-de-Uso.md) | Acceso al manual publicado y a las fuentes canónicas del manual y FAQ. |
| **Arquitectura y desarrollo** | [Arquitectura](./ARQUITECTURA.md) | Estructura del monorepo, variantes Pro/Lite, subsistemas y flujos de datos. |
| | [Guía de contribución](./CONTRIBUTING.md) | Configuración local, perfil de desarrollo (`ENTROPIA_DEV_PROFILE`), validación y flujo de trabajo. |
| | [Guía de diseño](./docs/GUIA_DISENO.md) | Tokens visuales, temas, tipografía y convenciones de interfaz. |
| **Integraciones y runtime** | [Asistentes externos (MCP)](./integrations/agents/README.es.md) | Conexión de asistentes MCP, herramientas disponibles, transporte local y aprobaciones. |
| | [Recursos de escritorio](./apps/desktop/src-tauri/resources/README.md) | Inventario de recursos empaquetados y modelo de `runtime-pack` fixture. |
| | [Mantenimiento del runtime-pack](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md) | Ensamblado, pruebas smoke, bootstrap firmado y actualización de payloads. |
| **Base de datos** | [SQLite](./SQLite.md) | Esquema, migraciones, tablas de sincronización e inspección de la base local. |
| | [Diagnóstico de base de datos](./DATABASE_DEBUGGING.md) | Consultas operativas para depurar persistencia y sincronización. |
| **Seguridad, privacidad y licencias** | [Firma de código](./CODE_SIGNING.md) | Política de firma, canales de distribución y cadena de suministro de releases. |
| | [Privacidad](./PRIVACY.md) | Datos locales, actividad de red, sincronización y controles del usuario. |
| | [Avisos de terceros](./THIRD_PARTY_NOTICES.md) | Dependencias compiladas, modelos de IA, payloads de runtime y política de licencias. |
| | [Licencia](./LICENSE) | Licencia MIT del proyecto. |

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

**IA local en Pro. APIs remotas y OCRL local en Lite.**

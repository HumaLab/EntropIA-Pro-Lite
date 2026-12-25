# Arquitectura técnica de EntropIA Pro y Lite

EntropIA (`v1.9.1+`) es una aplicación de escritorio construida sobre un monorepo **pnpm/Turborepo** con interfaz en **Svelte 5 + Vite 8** y backend nativo en **Tauri 2 + Rust**. Un único código base produce dos variantes —**Pro** (con inferencia local) y **Lite** (APIs remotas, salvo OCRL, que es local)— que comparten la misma superficie IPC de **352 comandos Tauri**, el mismo esquema SQLite de **66 migraciones** y el mismo directorio de archivo local (`com.entropia.shared`).

## Visión general de capas

```mermaid
flowchart TD
  UI["Interfaz Svelte 5\napps/desktop/src + @entropia/ui\n13 vistas + Ayuda embebida"]
  STORE["Capa de datos TS\n@entropia/store\nDrizzle ORM + 15 repos"]
  IPC["Puente IPC Tauri 2\n352 comandos idénticos en Pro y Lite\ncapabilities/default.json"]
  RUST["Backend Rust\napps/desktop/src-tauri/src"]

  DB["SQLite principal\ncom.entropia.shared/entropia.sqlite\n66 migraciones + autorizador 2 capas"]
  AGENTDB["SQLite del Agente\nEstado duradero entropia-agent"]
  KEYRING["Llavero del SO\n6 claves API + token de sync + tokens MCP"]

  LOCAL["IA local (Pro: local-ml; OCRL en Pro y Lite)\nMNN ocr-rs, PP-DocLayoutV4, PP-DocLayoutV3 layout_server.py,\nllama-server / llama-cpp-2, ort ONNX,\nparakeet-rs + Sortformer, runtime-pack Python"]
  REMOTE["APIs remotas (Pro y Lite)\nOpenRouter, Vercel fallback, GLM-OCR,\nAssemblyAI, Zotero, Nominatim, hlab.com.ar"]
  SYNC["Sincronización entre dispositivos\nConexión dedicada + 57 triggers\nHTTPS/TLS + Bearer (sin E2EE)"]
  MCP["Asistentes externos (MCP)\nrmcp loopback 127.0.0.1 + named pipe\n24 herramientas + entropia-agent-connector"]
  WEBVIEW["Navegador integrado\nWebview hijo Tauri\nurl_policy.rs, sin IPC expuesto"]

  UI --> STORE
  UI --> IPC
  STORE --> IPC
  UI -. controla límites .-> WEBVIEW
  IPC --> RUST
  RUST --> DB
  RUST --> AGENTDB
  RUST --> KEYRING
  RUST --> LOCAL
  RUST --> REMOTE
  RUST --> SYNC
  SYNC --> DB
  MCP --> RUST
  MCP --> DB
```

## Monorepo y variantes (patrón strangler)

El repositorio separa la aplicación de escritorio, los paquetes compartidos y los crates Rust independientes:

| Ruta | Rol |
|---|---|
| `apps/desktop` | Aplicación Tauri (`@entropia-pro/desktop`): frontend Svelte 5/Vite 8 y backend Rust en `apps/desktop/src-tauri`. |
| `packages/ui` | Biblioteca de componentes Svelte 5 y tokens CSS (`@entropia/ui`). |
| `packages/store` | Esquema Drizzle ORM, 66 migraciones SQL, repositorios y búsqueda FTS5/difusa (`@entropia/store`). |
| `packages/config-ts` | Configuraciones TypeScript compartidas (`@entropia/config-ts`). |
| `crates/` | Tres crates Rust independientes (`vecscan`, `internet-archive`, `entropia-agent-connector`). |

### Diferencia entre Pro y Lite

Ambas variantes se compilan desde el mismo árbol de código aplicando un **patrón strangler** en los módulos de inferencia y dependencias:

| Dimensión | EntropIA Pro | EntropIA Lite |
|---|---|---|
| Feature de Cargo | `--features local-ml` (habilita `paddle-ocr`, `ort`, `parakeet-rs`, `llama-cpp-2`) | Sin features locales (perfil lean por defecto); `ocr-rs`/MNN se compila igual, para OCRL |
| Variable de frontend | `VITE_LOCAL_ML=1` | `VITE_LOCAL_ML=0` |
| Configuración Tauri | `tauri.conf.json` + overlay de plataforma | `tauri.conf.json` + `tauri.lite.conf.json` + overlay Lite |
| Módulo de dependencias | `apps/desktop/src-tauri/src/deps/mod.rs` | `apps/desktop/src-tauri/src/deps/mod_lite.rs` |
| Superficie IPC | 352 comandos en `generate_handler!` (`src/lib.rs`) | Exactamente los mismos 352 comandos (con respuestas controladas cuando falta `local-ml`) |
| Archivo de datos | `<data>/com.entropia.shared` | Exactamente el mismo `<data>/com.entropia.shared` |

- **Invariante de compilación:** `apps/desktop/src-tauri/src/lib.rs` intercambia el módulo `deps` según `#[cfg(feature = "local-ml")]`, manteniendo alineadas las firmas de comandos y estructuras.
- **Permisos IPC:** `apps/desktop/src-tauri/capabilities/default.json` autoriza los permisos exclusivamente para la ventana principal (`"webviews": ["main"]`).
- **Compilación de release (`apps/desktop/src-tauri/build.rs`):** en Pro con `runtime-pack` de tipo `fixture` exige de forma estricta (`fail-closed`) las variables `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `_PUBLIC_KEY_ID` y `_PUBLIC_KEY_BASE64`; en Windows de release empaqueta las DLLs de Visual C++ desde `ENTROPIA_VC_RUNTIME_DIR` o `%WINDIR%\System32`.

## Persistencia y seguridad de datos

Toda la información de usuario vive en `<data>/com.entropia.shared` (o en `<data>/com.entropia.shared/dev-profiles/<nombre>` en perfiles de desarrollo en compilaciones debug; ver `apps/desktop/src-tauri/src/dev_profile.rs`).

### Base de datos principal y migraciones

- **Propiedad del esquema en Rust:** las **66 migraciones SQL** (`packages/store/src/migrations/0001_*.sql` a `0066_*.sql`) se aplican en el arranque del backend (`apps/desktop/src-tauri/src/db/migrations.rs`) antes de abrir la interfaz. El frontend (`@entropia/store` `runMigrations`) opera en modo de solo verificación.
- **Defensa SQL en dos capas (`db/commands.rs` + `db/authorizer.rs`):** las consultas enviadas por el renderer pasan primero por validación textual (capa 1) y luego por un `SQLite authorizer` instalado mediante guardia RAII sobre `ui_conn` (capa 2). La capa 2 bloquea `ATTACH`/`DETACH` (incluyendo `VACUUM`), toda sentencia DDL (`CREATE`/`DROP`/`ALTER`, `REINDEX`, `ANALYZE`), todo `PRAGMA` salvo `PRAGMA data_version` sin valor (requerido por FTS5), cualquier acceso a `app_settings` y cualquier escritura directa en tablas `sync_*` fuera de los triggers `trg_sync_*`.
- **Pasajes del grafo:** `db_graph_passages` recibe el identificador de colección y una revisión opcional, nunca SQL. La primera lectura calcula el SHA-256 de los títulos, las relaciones con evidencia y las menciones en orden. Si coinciden la revisión, la colección y la marca local validada en esta sesión, devuelve solo la revisión sin repetir la consulta completa. Ante cambios o si no puede comprobar la marca, recalcula el SHA-256. La interfaz vuelve a consultar los alias por separado antes de habilitar los pasajes.
- **Topología del grafo:** `db_graph_topology` recibe solo el identificador de colección y devuelve los extremos de cada relación (`[sujeto, predicado, objeto]`) en el mismo orden que `db_graph_passages`, sin evidencia ni revisión. Usa una conexión propia de solo lectura (`graph_read_conn`), que se abre con la primera lectura y no espera a `ui_conn` ni a `worker_conn`. La interfaz la usa para dibujar antes el grafo, sin controles; solo la lectura completa lo confirma y habilita. Si falla o llega tarde, se ignora.
- **Estado del Agente de Investigación:** el motor duradero `entropia-agent` (`apps/desktop/src-tauri/src/research.rs`) mantiene su propia base SQLite de estado y carpeta de artefactos separadas del archivo principal.

### Credenciales y aislamiento de archivos

- **Seis claves secretas en el llavero del SO (`apps/desktop/src-tauri/src/settings.rs`):** `openrouter_api_key`, `assemblyai_api_key`, `glm_ocr_api_key`, `zotero_api_key`, `hlab_publish_key` y `vercel_ai_gateway_api_key` se almacenan bajo el servicio `"com.entropia.desktop credentials"`. En `app_settings` solo persiste el marcador `secret_ref:<clave>`.
- **Token de sincronización separado (`apps/desktop/src-tauri/src/sync/session.rs`):** vive en un servicio independiente (`"com.entropia.lite sync"`), de modo que cerrar sesión en sincronización nunca altera las claves de proveedores.
- **Tokens de asistentes MCP (`apps/desktop/src-tauri/src/automation/access.rs`):** viven bajo `"com.entropia.agent-connector"` (con respaldo en archivo protegido `agent-tokens/` si el sistema carece de llavero).
- **Claves de configuración solo backend:** los prefijos `runtime_bootstrap_` y `backend_grant.` (como las carpetas otorgadas para Zotero o copias de seguridad) y la clave heredada `zotero_data_dir` están bloqueados para escritura desde el renderer.
- **Restricciones de archivos y protocolo de recursos:** `capabilities/default.json` niega en `fs:scope` cualquier acceso directo del renderer a `$DATA/com.entropia.shared/**/*.sqlite*` y `$LOCALDATA/com.entropia.shared/**/*.sqlite*`, mientras que `assetProtocol` se limita al directorio de archivo compartido.

## Sincronización entre dispositivos (`sync/*`)

El motor de sincronización (`apps/desktop/src-tauri/src/sync/`) opera sobre una **conexión SQLite dedicada**, separada de `ui_conn`, para no bloquear la interfaz ni interferir con el autorizador del renderer.

| Componente | Detalle verificado |
|---|---|
| Tablas sincronizadas (`sync/capture.rs`) | **19 tablas** (`collections`, `items`, `assets`, `notes`, `annotations`, `extractions`, `transcriptions`, `layouts`, `entities`, `triples`, `topics`, `item_topics`, `llm_results`, `rag_conversations`, `rag_messages`, `vec_assets`, `web_sources`, `web_captures`, `entity_aliases`). |
| Triggers de captura (`sync/capture.rs`) | **57 triggers** (`AFTER INSERT`, `AFTER UPDATE` y `AFTER DELETE` por cada una de las 19 tablas). |
| Tablas internas `sync_*` (`sync/schema.rs`) | **13 tablas** (`sync_meta`, `sync_oplog`, `sync_row_versions`, `sync_conflicts`, `sync_pending_rows`, `sync_pending_blobs`, `sync_web_pending_blobs`, `sync_pending_fts`, `sync_topic_aliases`, `sync_blob_index`, `sync_derived_vectors`, `sync_derived_ocr_pages`, `sync_derived_contracts`). |
| Canales opcionales por capacidad | `web-capture-v1` (capturas del Navegador), `entity-aliases-v1` (alias globales), `writing-envelope-v1` (manuscritos y compartidos de Escritura), `research-envelope-v1` (trabajos terminales de Investigación) y `bibliography-derived-v1` (vectores y OCR derivados de Biblioteca; contrato en `src/sync/derived_protocol.md`). |
| Transporte y autenticación (`sync/http.rs`) | **HTTPS/TLS obligatorio** (salvo loopback explícito en perfil de desarrollo mediante `ENTROPIA_DEV_SYNC_SERVER`) + token Bearer por dispositivo. |

> **Aviso de seguridad sobre cifrado:** la sincronización protege el transporte mediante HTTPS/TLS y controla el acceso por token de dispositivo, pero **no implementa cifrado de extremo a extremo en cliente (E2EE)**. El servidor de sincronización almacena los registros y adjuntos necesarios para replicar el archivo entre dispositivos y compartir manuscritos.

## Motores de IA: local (Pro) frente a remoto (Pro y Lite)

### Pila local (solo Pro con `local-ml`, salvo OCRL)

| Capacidad | Motores y archivos clave | Ejecución |
|---|---|---|
| OCR ligero (OCRL) en Lite; en Pro, a elección | Motor compartido `tiny` (`ocr/shared_engine.rs`): `PP-DocLayoutV4` (`ocr/layout_v4.rs`) + `PP-OCRv6` Tiny (`ocr/paddle.rs`), con un paquete que se descarga una sola vez con consentimiento (67 MiB, `ocr/ppocr_v6_local.rs`). En Pro se elige con el ajuste `ocrl_engine`. Lo usan el botón, la corrección de cajas, los lotes y la Biblioteca. | Nativo en Rust/MNN. |
| OCRL predeterminado de Pro | Motor `v5_latin`, incluido y activo mientras `ocrl_engine` no diga `tiny`: `PP-DocLayoutV3` + `PP-OCRv5_mobile_det.mnn` + `latin_PP-OCRv5_mobile_rec_infer.mnn` (`ocr/paddle.rs`). Lo usan el botón, la corrección de cajas, los lotes y la Biblioteca. Con `tiny` elegido, sigue leyendo la Biblioteca y las cajas corregidas mientras falta el paquete compartido. | Nativo en Rust/MNN. |
| Detección de diseño (OCRH local y OCRL con `PP-OCRv5`) | `PP-DocLayoutV3` mediante el servidor persistente `scripts/layout_server.py` (`ocr/layout_server.rs`, timeout 300 s por página e inactividad) con respaldo por página en `scripts/layout_v3.py`. | Subproceso Python del `runtime-pack`. |
| OCR de alta precisión (OCRH), corrección OCR y LLM local en GPU | Servidor `llama-server` compartido para **GLM-OCR**, **PaddleOCR-VL 1.6 GGUF**, **Qwen3-VL** (corrección OCR) y **Gemma 4** en GPU (`ocr/glm_ocr.rs`, `ocr/paddle_vl.rs`, `llm/`), más inferencia embebida con `llama-cpp-2` (`llm/engine.rs`). | `llama-server` / `llama-cpp-2`. |
| Embeddings y reranking locales | `ort` (ONNX Runtime) con **BGE-M3** (1024 dimensiones) y **`bge-reranker-v2-m3`** (`nlp/`, `rag/reranker.rs`). | Nativo en Rust/ONNX. |
| Transcripción y diarización local | `parakeet-rs` sobre ONNX + diarización **Sortformer** (y alternativa **Whisper** en Python; `transcription/`). | Nativo ONNX / Python. |
| Entorno Python gestionado | `runtime-pack` independiente descargado por bootstrap verificado con firma **Ed25519** para perfiles **CPU y CUDA** (`runtime/`, `resources/runtime-pack/MAINTENANCE.md`). | Gestionado bajo el directorio de la app. |

### Pila remota (disponible en Pro y Lite)

| Capacidad | Proveedor y configuración por defecto |
|---|---|
| LLM general (resúmenes, NER, tripletas, RAG, Escritura, Investigación, Ayuda) | **OpenRouter** con `openai/gpt-6-luna` por defecto (`settings.rs`), respaldo opcional automático en **Vercel AI Gateway** (`vercel_ai_gateway_api_key`) o URL personalizada compatible con la API de OpenAI. |
| Corrección de OCR remota | **OpenRouter** con `google/gemini-2.5-flash-lite` por defecto (`DEFAULT_OCR_CORRECTION_OPENROUTER_MODEL`). |
| Reranking remoto (Lite o modo remoto) | **OpenRouter** con `cohere/rerank-4-fast` por defecto (`rag/reranker.rs`). |
| OCRH remoto | API de **GLM-OCR** (`glm_ocr_api_key`). En Lite también lee la Biblioteca, salvo que `library_ocr_engine` sea `ocrl`. |
| Transcripción remota | API de **AssemblyAI** (`assemblyai_api_key`, con opción de identificación de hablantes). |
| Integraciones de dominio | **Zotero Web API** (`zotero_web.rs`), **Nominatim** (`geo/`), **Internet Archive** (`crates/internet-archive`) y publicación de Escritura en **`hlab.com.ar`** (`writing/publish.rs`). |

Las cinco APIs de proveedores (`openrouter`, `vercel`, `assemblyai`, `glm_ocr`, `zotero`) admiten encendido y apagado sin borrar la clave mediante banderas `<clave>_disabled`.

## Módulos funcionales clave

- **Espacio de trabajo y navegación (`apps/desktop/src/lib/navigation.ts`, `workspace.ts`):** 13 vistas de navegación (`home`, `collections`, `collection`, `item`, `db-browser`, `rag-chat`, `research`, `investigation`, `writing`, `biblioteca`, `bibliography-work`, `settings`, `navegador`) con pestañas múltiples y vista dividida en dos paneles, acompañadas por el panel embebido de Ayuda (`HelpView.svelte`).
- **Navegador integrado (`apps/desktop/src-tauri/src/navegador/`):** disponible incondicionalmente en Pro y Lite mediante un **webview hijo de Tauri** (`unstable`). Aplica una política estricta de URLs y direcciones públicas (`url_policy.rs`) y **no expone ningún comando IPC** a las páginas web cargadas (`capabilities/default.json` limita los permisos a `"main"`). Soporta capturas web, descargas, fuentes guardadas y copia hacia Zotero.
- **Escritura (`apps/desktop/src-tauri/src/writing/`, `packages/ui/src/components/WritingEditor/`):** editor basado en **Tiptap 3** con citas CSL renderizadas en Rust mediante **`hayagriva`**, diario de escritura anticipada (`writing_journal`) para recuperación ante cierres inesperados, historial de versiones con retención, agente de redacción de 14 acciones basado solo en propuestas revisables, sincronización/compartición (`writing-envelope-v1`) y publicación en `hlab.com.ar`.
- **Biblioteca Zotero (`apps/desktop/src-tauri/src/bibliography/`):** lectura de bibliotecas locales de Zotero (con permiso de carpeta otorgado solo por diálogo nativo `backend_grant.*`) y sincronización con la Web API, búsqueda vectorial cuantizada en memoria mediante [`crates/vecscan`](./crates/README.md#vecscan), anotaciones bidireccionales y reprocesamiento selectivo de texto dañado.
- **Ayuda embebida (`apps/desktop/src-tauri/src/help/`):** compila dentro del binario mediante `include_str!` las fuentes en español (`manual-usuario.md`, `preguntas-frecuentes.md` y `mapa-de-pantallas.md`), combinando respuestas deterministas locales, diagnóstico saneado y un puente en proceso hacia herramientas seguras de `automation/mcp.rs`.
- **Procesamiento por lotes (`apps/desktop/src-tauri/src/processing/`):** cola persistente y recuperable en SQLite para OCR, embeddings, NER, tripletas, corrección OCR, resúmenes por página, extracción por esquemas personalizados y sincronización de Biblioteca.
- **Copias de seguridad (`apps/desktop/src-tauri/src/backup.rs`):** instantánea coherente de `entropia.sqlite` más copia atómica (`.partial` → `entropia-backup-<UTC>`) con programación diaria/semanal y retención configurable (1–100, por defecto 5). Excluye explícitamente los archivos vivos de SQLite (`entropia.sqlite`, `-wal`, `-shm`), `dev-profiles/`, `models/` y el estado de credenciales MCP (`agent-tokens/`, `agent-access.json`, `agent-endpoint.json`).

## Asistentes externos (MCP)

El subsistema `apps/desktop/src-tauri/src/automation/` expone un servidor MCP Streamable HTTP sobre **`rmcp`** (protocolo `entropia-agent/1`), desactivado por defecto y compartido de forma idéntica entre Pro y Lite:

- **Transporte local exclusivo:** escucha únicamente en `127.0.0.1:<puerto efímero>` y, en Windows, también en un *named pipe* privado por arranque (`\\.\pipe\entropia-agent-<aleatorio>`) con DACL restringida al usuario actual.
- **Autenticación y prueba de instancia:** cada cliente emparejado recibe un token Bearer guardado en el llavero del SO; el conector verifica una prueba **HMAC-SHA256** por arranque contra `agent-endpoint.json` para evitar suplantación de puerto.
- **Superficie de herramientas:** `automation/mcp.rs` expone **24 herramientas** de negocio con validación estricta de argumentos (`deny_unknown_fields`), ámbitos (`read`, `local_write`, `remote_spend`), diálogo de aprobación humana en la app para gasto remoto, importaciones, edición de texto y borrados, y registro local en `<cache>/logs/agent-audit.jsonl`.
- **Conector sidecar:** [`crates/entropia-agent-connector`](./crates/README.md#entropia-agent-connector) traduce `stdio` ↔ HTTP/*named pipe* y se distribuye en todos los instaladores. Para la guía completa de uso y el catálogo de las 24 herramientas, véase [integrations/agents/README.es.md](./integrations/agents/README.es.md).

## Siguientes lecturas

- [CONTRIBUTING.md](./CONTRIBUTING.md) — preparación del entorno, perfiles de desarrollo y validaciones.
- [SQLite.md](./SQLite.md) — detalle completo de migraciones, triggers y tablas del archivo.
- [DOCUMENTACION.md](./DOCUMENTACION.md) — índice maestro de toda la documentación en español.

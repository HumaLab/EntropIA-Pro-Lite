# `@entropia-pro/desktop`

Aplicación de escritorio principal de **EntropIA Pro y Lite** (`v1.9.1+`), construida con **Svelte 5**, **Vite 8** y **Tauri 2 (Rust)**. Este paquete es la fuente única de verdad de la versión de la aplicación (`package.json`) y concentra tanto la interfaz de usuario (`src/`) como el backend nativo (`src-tauri/`).

## Estructura general

| Ruta | Responsabilidad |
|---|---|
| `src/` | Frontend Svelte 5 + TypeScript: 13 vistas de navegación (`src/views/`), panel de Ayuda integrado (`HelpView.svelte`), estado de pestañas/vista dividida y puentes IPC (`src/lib/`). |
| `src-tauri/` | Backend Rust/Tauri 2: 325 comandos IPC (`src/lib.rs`), SQLite, sincronización, procesamiento por lotes, motores de IA locales y remotos, Escritura, Biblioteca, Navegador, Ayuda y servidor MCP. |
| `scripts/` | Automatización de build, empaquetado, verificación de binarios, mapa de pantallas y versionado. |

### Vistas y Configuración

- **13 vistas de navegación (`src/lib/navigation.ts`):** `home`, `collections`, `collection`, `item`, `db-browser`, `rag-chat`, `research`, `investigation`, `writing`, `biblioteca`, `bibliography-work`, `settings` y `navegador`, además del panel embebido de Ayuda (`HelpView.svelte`).
- **Pestañas de Configuración (`src/views/SettingsView.svelte`):** **17 pestañas en Pro** (`engines`, `api`, `localModels`, `prompts`, `modelParams`, `ragParams`, `agentParams`, `sync`, `assistants`, `help`, `dependencias`, `batch`, `aliases`, `logs`, `backup`, `maintenance`, `appearance`) y **14 en Lite** (oculta `engines`, `localModels` y `dependencias` cuando `VITE_LOCAL_ML=0`).

## Variantes Pro y Lite

| Parámetro | Pro | Lite |
|---|---|---|
| Frontend (`src/lib/capabilities.ts`) | `VITE_LOCAL_ML=1` (por defecto en dev) | `VITE_LOCAL_ML=0` |
| Backend Cargo | `--features local-ml` | Sin features (por defecto en `Cargo.toml`) |
| Overlays Tauri | `tauri.conf.json` + overlay de plataforma (`tauri.windows.conf.json`, `tauri.pro.linux.conf.json`, `tauri.connector.pro.conf.json`) | `tauri.conf.json` + `tauri.lite.conf.json` + overlay Lite (`tauri.lite.windows.conf.json`, `tauri.lite.linux.conf.json`, `tauri.lite.macos.conf.json`, `tauri.connector.conf.json`) |

> Usar siempre `ENTROPIA_DEV_PROFILE=<nombre>` al ejecutar `pnpm exec tauri dev` para no abrir el archivo real compartido (`com.entropia.shared`). Véase [CONTRIBUTING.md](../../CONTRIBUTING.md#perfiles-de-desarrollo-regla-crítica).

## Scripts del paquete (`package.json`)

| Script | Comando | Uso |
|---|---|---|
| `dev` | `vite` | Servidor de desarrollo frontend en el puerto fijo `1420`. |
| `build` | `vite build` | Compila los artefactos estáticos del frontend en `dist/`. |
| `typecheck` | `svelte-check --tsconfig ./tsconfig.json --fail-on-warnings` | Comprobación estricta de tipos (cero advertencias; repetir con `VITE_LOCAL_ML=0` para Lite). |
| `lint` | `eslint src --max-warnings 0` | Reglas ESLint (incluye prohibición de importaciones directas de `@tabler/icons-svelte-runes`). |
| `test` | `vitest run` | Suite unitaria y de componentes sobre `happy-dom` (refleja `VITE_LOCAL_ML`). |
| `help:screen-map` | `node scripts/build-help-screen-map.mjs` | Regenera `manual/manual-usuario/mapa-de-pantallas.md` desde las etiquetas de la UI. |
| `help:screen-map:check` | `node scripts/build-help-screen-map.mjs --check` | Verifica que el mapa de pantallas esté sincronizado con la interfaz. |
| `tauri:dev:isolated` | `tauri dev --config src-tauri/tauri.dev.conf.json` | Arranque de desarrollo con configuración Tauri aislada. |

### Scripts auxiliares en `apps/desktop/scripts/`

| Archivo | Función |
|---|---|
| `build-agent-connector.mjs` | Compila `crates/entropia-agent-connector` y lo ubica en `src-tauri/binaries/` con el triple de destino y nombre de variante (`--variant pro` o Lite). |
| `version.mjs` | Propaga (`bump`) o verifica (`check`) la versión desde `apps/desktop/package.json` en todas las declaraciones derivadas. |
| `verify-binaries.mjs` | Valida binarios comprometidos contra `src-tauri/binary-provenance.json` (`check` y `verify-upstream`). |
| `check-runtime-bootstrap.mjs` | Verifica el contrato del manifiesto y bootstrap firmado del `runtime-pack`. |
| `fetch-pdfium.sh` | Descarga la biblioteca nativa PDFium requerida antes de empaquetar `.deb` en Linux. |
| `fetch-llama-server.sh` | Descarga binarios de `llama-server` para desarrollo/empaquetado de inferencia local. |

## Organización de `src-tauri/`

- `src/db/`: apertura del archivo compartido, aplicación de 66 migraciones SQL en arranque y autorizador SQLite de 2 capas.
- `src/sync/`: motor de sincronización en conexión dedicada, 57 triggers y canales opcionales.
- `src/processing/`: cola persistente de lotes y extracción por esquemas.
- `src/ocr/`, `src/llm/`, `src/nlp/`, `src/transcription/`, `src/runtime/`, `src/deps/`: motores de IA locales (`local-ml`) y remotos, más bootstrap del `runtime-pack`.
- `src/writing/`, `src/bibliography/`, `src/navegador/`, `src/rag/`, `src/research.rs`, `src/internet_archive/`, `src/help/`, `src/backup.rs`: dominios funcionales de la aplicación.
- `src/automation/`: servidor MCP local (`rmcp`, 24 herramientas), permisos, aprobaciones y auditoría.
- `capabilities/default.json`: lista blanca de permisos IPC exclusivamente para el webview `"main"` y bloqueos `fs:scope`.

## Documentación relacionada

- [ARQUITECTURA.md](../../ARQUITECTURA.md) — diseño integral y diagrama de capas.
- [CONTRIBUTING.md](../../CONTRIBUTING.md) — perfiles de desarrollo, comandos de compilación y validaciones.
- [src-tauri/resources/README.md](./src-tauri/resources/README.md) — recursos empaquetados y `runtime-pack`.
- [integrations/agents/README.es.md](../../integrations/agents/README.es.md) — integración con asistentes externos por MCP.
- [DOCUMENTACION.md](../../DOCUMENTACION.md) — índice maestro de documentación en español.

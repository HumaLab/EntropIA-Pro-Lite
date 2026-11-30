# Guía de contribución y desarrollo

Esta guía describe cómo configurar el entorno local, ejecutar **EntropIA Pro y Lite** de forma segura sin alterar archivos reales, pasar las validaciones obligatorias antes de abrir un Pull Request y mantener actualizada la documentación del proyecto.

## Arranque rápido

1. Instalar los requisitos base:
   - **Node.js** `22+`
   - **pnpm** `9.x` (versión fijada en `package.json`: `9.15.4`)
   - **Rust** `1.92.0` (fijada en [`rust-toolchain.toml`](./rust-toolchain.toml))
   - **Windows:** toolchain de compilación **MSVC** (Visual Studio Build Tools con carga de trabajo de escritorio en C++).
2. Instalar dependencias exactamente desde el lockfile:
   ```bash
   pnpm install --frozen-lockfile
   ```
3. Ejecutar la aplicación siempre con un **perfil de desarrollo aislado** (ver sección siguiente):
   ```bash
   cd apps/desktop
   ENTROPIA_DEV_PROFILE=dev pnpm exec tauri dev
   ```
4. Verificar en la salida de consola que aparezca `profile=dev:dev` y `sync=disabled` antes de interactuar con la ventana.

## Perfiles de desarrollo (regla crítica)

> **Nunca ejecutar `tauri dev` contra el archivo real cuando existan migraciones nuevas o cambios experimentales.**

Por defecto, `tauri dev` abre el mismo archivo que la aplicación instalada (`%APPDATA%\com.entropia.shared` en Windows, `~/.local/share/com.entropia.shared` en Linux o `~/Library/Application Support/com.entropia.shared` en macOS) y reutiliza su sesión de sincronización del llavero del SO. Aplicar una migración nueva sobre ese archivo es irreversible y un solo ciclo de sincronización elevaría el `schema_tag` de la cuenta para todos los dispositivos.

### Cómo usar `ENTROPIA_DEV_PROFILE`

Implementado en [`apps/desktop/src-tauri/src/dev_profile.rs`](./apps/desktop/src-tauri/src/dev_profile.rs), disponible **solo en compilaciones debug** (las compilaciones release eliminan la lectura en tiempo de compilación):

- **Valor permitido:** 1 a 32 caracteres de `A-Z`, `a-z`, `0-9`, `-` y `_`. Un valor inválido aborta el arranque (nunca cae al archivo real).
- **Directorios aislados:** los datos pasan a `<data>/com.entropia.shared/dev-profiles/<nombre>` y la caché a `<localdata>/com.entropia.shared/dev-profiles/<nombre>`.
- **Verificación obligatoria en el arranque:** comprobar que la primera línea de log muestre:
  ```text
  [setup] profile=dev:<nombre> data_dir=... cache_dir=... sync=disabled
  ```
  Si dice `profile=shared`, cerrar la aplicación inmediatamente.

### Variables de desarrollo y advertencias

| Variable (solo debug) | Efecto y restricciones |
|---|---|
| `ENTROPIA_DEV_PROFILE=<nombre>` | Aísla archivo y caché y desactiva la sincronización (`sync_disabled_in_dev_profile`). |
| `ENTROPIA_DEV_SYNC_SERVER=http://127.0.0.1:<puerto>` | Requiere `ENTROPIA_DEV_PROFILE`. Rehabilita sincronización únicamente contra un origen loopback exacto (`127.0.0.1`, `localhost` o `[::1]` por `http` con puerto explícito) y usa una entrada de llavero separada por perfil. |
| `ENTROPIA_DEV_HLAB_URL=http://127.0.0.1:<puerto>` | Redirige la publicación de Escritura (`writing/publish.rs`) a una instancia local de `hlab.com.ar`. En un perfil de desarrollo sin esta variable, publicar falla de forma segura (`hlab_disabled_in_dev_profile`). |

- **Llavero compartido de claves API:** las entradas de claves de proveedores (`com.entropia.desktop credentials`) se comparten a nivel de usuario del SO. Guardar una clave desde Configuración dentro de un perfil reemplaza la clave de la aplicación instalada. Para reutilizar una clave existente sin sobrescribirla, insertar solo la referencia (`secret_ref:<clave>`) en `app_settings` del perfil y probar conexión dejando el campo vacío.
- **Zotero Web API:** el perfil desactiva únicamente la sincronización de EntropIA; si el perfil tiene clave de Zotero, las escrituras hacia la Web API de Zotero actúan sobre la cuenta real de Zotero.

## Ejecutar y compilar Pro frente a Lite

Todos los comandos de Tauri deben ejecutarse desde `apps/desktop/` (o con `pnpm --filter @entropia-pro/desktop`) usando **`pnpm exec tauri ...`**, nunca `pnpm tauri ... -- ...` (pnpm puede consumir el primer `--` y romper el reenvío de argumentos a Cargo).

> **Advertencia en PowerShell:** `$env:VITE_LOCAL_ML` persiste durante toda la sesión de terminal. Limpiar o reasignar la variable al cambiar entre Pro y Lite (`Remove-Item Env:VITE_LOCAL_ML`).

### Desarrollo local

```powershell
# Lite (sin compilación MNN/local-ml)
cd apps/desktop
$env:ENTROPIA_DEV_PROFILE = "lite-dev"
$env:VITE_LOCAL_ML = "0"
pnpm exec tauri dev --config src-tauri/tauri.lite.conf.json

# Pro (local-ml; la primera compilación de MNN en Windows puede tardar ~30 min)
cd apps/desktop
$env:ENTROPIA_DEV_PROFILE = "pro-dev"
$env:VITE_LOCAL_ML = "1"
pnpm exec tauri dev --features local-ml
```

Para desarrollo con ventana/configuración aislada también existe el atajo raíz `pnpm desktop:dev:isolated` (usa `src-tauri/tauri.dev.conf.json`).

### Conector de asistentes (`entropia-agent-connector`)

La configuración base `tauri.conf.json` no empaqueta el conector para no bloquear `cargo test`/`cargo clippy` en desarrollo. En cualquier compilación de instalador debe compilarse primero y adjuntarse su overlay:

```bash
# Desde la raíz del repositorio (o usando pnpm connector:build)
node apps/desktop/scripts/build-agent-connector.mjs --target <triple>
# Añadir --variant pro para generar entropia-pro-agent-connector
```

Luego incluir `--config src-tauri/tauri.connector.conf.json` (Lite) o `--config src-tauri/tauri.connector.pro.conf.json` (Pro) en `tauri build`.

### Formas de compilación de instaladores

- **Lite Windows (NSIS/MSI):**
  ```powershell
  cd apps/desktop
  $env:VITE_LOCAL_ML = "0"
  pnpm exec tauri build --config src-tauri/tauri.lite.conf.json --config src-tauri/tauri.lite.windows.conf.json --config src-tauri/tauri.connector.conf.json --bundles nsis,msi
  ```
  El segundo overlay reemplaza la lista de recursos de Windows para excluir el payload exclusivo de Pro (`uv`, modelos, `runtime-pack`, scripts). No pasar `--features local-ml`.
- **Pro Linux (`.deb`):** descargar primero PDFium con `bash apps/desktop/scripts/fetch-pdfium.sh linux-x64` y compilar con `--config src-tauri/tauri.pro.linux.conf.json --config src-tauri/tauri.connector.pro.conf.json --features local-ml --bundles deb`.
- **Pro release con `runtime-pack` de tipo `fixture` (Windows/Linux):** `apps/desktop/src-tauri/build.rs` exige las tres variables `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID` y `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64`; las compilaciones Lite no las requieren.

## Validaciones obligatorias antes de abrir un PR

| Comprobación | Comando | Qué verifica |
|---|---|---|
| Lint del monorepo | `pnpm lint` | ESLint con `--max-warnings 0` en todos los paquetes. |
| Tipado Pro (por defecto) | `pnpm typecheck` | `tsc` y `svelte-check --fail-on-warnings`. |
| Tipado Lite | `VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop typecheck` | Rutas condicionales de Lite sin `LOCAL_ML`. |
| Formato | `pnpm format:check` | Prettier en `apps/desktop/src`, `packages/ui/src` y `packages/store/{src,scripts}`. |
| Tests TS (Pro) | `pnpm test` | Vitest en `packages/store`, `packages/ui` y `apps/desktop`. |
| Tests TS (Lite) | `VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop test` | Comportamiento específico de la variante Lite. |
| Coherencia de versión | `pnpm version:check` | Sincronización de versión a partir de `apps/desktop/package.json`. |
| Procedencia de binarios | `pnpm binaries:check` | Integridad frente a `apps/desktop/src-tauri/binary-provenance.json`. |
| Mapa de pantallas | `pnpm --filter @entropia-pro/desktop help:screen-map:check` | Que `mapa-de-pantallas.md` coincida con la interfaz actual. |
| Tests Rust | `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml` | Pruebas unitarias e integración del backend (ejecutar también tests en los crates modificados bajo `crates/`). |
| Clippy Rust | `cargo clippy --manifest-path apps/desktop/src-tauri/Cargo.toml -- -D warnings` | Cero advertencias en Rust. |
| Reporte de calidad Rust | `pnpm rust:quality:report` | Contrato de calidad Rust (en Linux/macOS requiere PowerShell 7 `pwsh`). |

## Reglas clave del repositorio

- **Política de cero advertencias:** `eslint` ejecuta `--max-warnings 0` y `svelte-check` ejecuta `--fail-on-warnings`. Tipar explícitamente en lugar de usar `any` (o justificar en línea); las variables o argumentos con prefijo `_` están permitidos por configuración.
- **Iconografía centralizada (`ActionIcon`):** ESLint prohíbe importar directamente `@tabler/icons-svelte-runes` en `apps/**` y `packages/**`. Para añadir un icono nuevo, registrarlo en `ACTION_ICON_NAMES` y mapearlo en `packages/ui/src/components/Button/ActionIcon.svelte`.
- **Catálogo compartido de Tiptap y Leaflet:** sus versiones se declaran una sola vez en `catalog:` dentro de `pnpm-workspace.yaml`. Toda dependencia de tiempo de ejecución de Tiptap/ProseMirror debe declararse tanto en `packages/ui` como en `apps/desktop` y listarse en `optimizeDeps.include` de `apps/desktop/vite.config.ts` para evitar duplicación de `prosemirror-state`.
- **Estabilidad de serialización del editor:** las pruebas golden `packages/ui/src/components/WritingEditor/serialization-golden.test.ts` y `packages/ui/src/components/NoteEditor/__tests__/note-serialization-golden.test.ts` fijan el JSON de manuscritos y el HTML de notas sincronizados. No actualizar snapshots al subir Tiptap si introduce atributos nuevos incompatibles con versiones anteriores; normalizar en `createWritingExtensions`.
- **Doble renderizador Markdown:** `apps/desktop/src/lib/markdown.ts` renderiza salida no confiable de LLM escapando HTML primero; `markdown-it` (`apps/desktop/src/lib/ocr-rich-text.ts`) se usa únicamente para texto OCR seguido de `sanitizeOcrHtml`. Nunca enrutar salida de LLM por `markdown-it`.
- **Aumento de versión:** utilizar exclusivamente `pnpm version:bump x.y.z` (`apps/desktop/package.json` es la fuente única de verdad) y confirmar con `pnpm version:check`.
- **Binarios versionados:** al agregar o reemplazar cualquier binario comprometido en el repositorio, actualizar `apps/desktop/src-tauri/binary-provenance.json` y validar con `pnpm binaries:check` (y `pnpm binaries:verify-upstream` para binarios de terceros fijados).
- **Commits:** usar **Conventional Commits** (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`), agrupados en unidades de trabajo revisables junto con sus pruebas y documentación.

## Mantenimiento de la documentación y del manual

Cuando un cambio altera comportamiento visible, rutas o configuración:

1. **Paridad bilingüe:** mantener alineados los pares `*.md` (español) y `*.en.md` (inglés) en la raíz, en `manual/manual-usuario/` y en `apps/desktop/src-tauri/resources/`.
2. **Invariantes del manual (`manual/manual-usuario/manual-usuario.md`):**
   - Preservar exactamente los **21 capítulos numerados** con su ancla `<a id="capitulo-N..."></a>` y encabezado `## Capítulo N. ...`, más anexos y `## Índice` coherente.
   - Mantener todas las imágenes referenciadas bajo `manual/manual-usuario/images/`.
3. **Invariantes de Preguntas frecuentes (`manual/manual-usuario/preguntas-frecuentes.md`):**
   - Preservar exactamente **10 entradas** en `## Primeros pasos` y **20 entradas** en `## Preguntas frecuentes`, exactamente **3 variantes** por entrada separadas por `;`, pasos numerados (`1.`) y referencias `Fuente: capítulo › sección` coincidentes con el manual.
4. **Mapa de pantallas:** regenerar con `pnpm --filter @entropia-pro/desktop help:screen-map` si cambian vistas o cadenas clave y verificar con `help:screen-map:check`.
5. **Compilación y verificación del manual:**
   ```bash
   # Compilar el sitio HTML del manual (requiere: pip install -r manual/manual-usuario/requirements.txt)
   python manual/manual-usuario/build_html.py --out _site

   # Validar invariantes de ayuda y empaquetado documental
   cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib help::
   pnpm --filter @entropia-pro/desktop test -- src/lib/runtime-packaging.test.ts src/lib/help-screen-map.test.ts src/lib/help.test.ts
   ```
6. **Índice maestro:** al agregar un nuevo documento en español, registrarlo en [DOCUMENTACION.md](./DOCUMENTACION.md).

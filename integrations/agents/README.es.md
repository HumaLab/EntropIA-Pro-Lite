# Asistentes externos por MCP

**English:** [README.md](./README.md) · Contrato de protocolo: [PROTOCOL.md](./PROTOCOL.md) · Inventario de capacidades: [INVENTORY.md](./INVENTORY.md)

Un asistente externo —**Claude Code**, **Codex**, **OpenCode**, **Pi**, **Antigravity**, **Gemini CLI / Gemini Code Assist**, **GitHub Copilot**, **Cursor** o cualquier cliente compatible con **MCP**— puede consultar el archivo local de EntropIA (Pro o Lite) y, si el usuario otorga permisos adicionales, editar el corpus o solicitar lotes de procesamiento con aprobación explícita dentro de la aplicación.

La integración está **desactivada por defecto**, escucha **únicamente en el equipo local** y comparte exactamente la misma implementación en EntropIA Pro y EntropIA Lite.

## Arquitectura y modelo de seguridad

| Capa | Implementación | Garantía |
|---|---|---|
| Endpoint MCP | `apps/desktop/src-tauri/src/automation/server.rs` (`rmcp`, protocolo `entropia-agent/1`) | Escucha solo en `127.0.0.1:<puerto efímero>` (`/mcp`) y, en Windows, también en un *named pipe* privado por arranque (`\\.\pipe\entropia-agent-<aleatorio>`) con DACL exclusiva del usuario actual. Si el interruptor está apagado, nada escucha. |
| Prueba de instancia | `automation/proof.rs` + `crates/entropia-agent-connector/src/proof.rs` | El archivo de descubrimiento (`agent-endpoint.json`) incluye una clave por arranque (`instanceKey`). El conector exige respuesta **HMAC-SHA256** válida para evitar que otro proceso suplante el puerto. |
| Credenciales por cliente | `automation/access.rs` | Cada asistente emparejado obtiene un ID (`cl_...`) y un token Bearer guardado en el llavero del SO (`"com.entropia.agent-connector"`), o en un archivo protegido (`agent-tokens/`, permisos `0600`) si la máquina no tiene llavero. La configuración del asistente nunca contiene tokens. |
| Auditoría local | `automation/audit.rs` | Registra cada llamada permitida o rechazada en `<cache>/logs/agent-audit.jsonl` (quién, qué herramienta, resultado, IDs y solo longitud de búsquedas; nunca consultas ni tokens). |
| Revocación inmediata | **Configuración → Asistentes → Revocar** | Invalida el token en la petición siguiente, incluso si alguien guardó una copia. |

## Ámbitos de permiso y aprobaciones en la aplicación

Todo asistente recién emparejado comienza con permiso **solo de lectura (`read`)**. En **Configuración → Asistentes** se pueden activar tres casillas adicionales por cliente (desmarcarlas surte efecto inmediato):

| Casilla en Configuración | Ámbito | Qué habilita |
|---|---|---|
| *(predeterminado al emparejar)* | `read` | Consultar estado, colecciones, ítems, texto por páginas, pasajes indexados, trabajos, aprobaciones y estado de modelos/motores. |
| **Preparar procesamiento y editar el corpus** | `local_write` | Preparar lotes pausados, cambiar prioridad, procesar un documento y una operación, pausar/cancelar lotes, crear/editar colecciones y metadatos, reindexar, listar carpetas de entrada, instalar modelos locales (Pro), cambiar motores/APIs (sin ver ni escribir claves) y **solicitar** (con aprobación en la app) importaciones, edición de texto reconocido y borrados. |
| **Pedir procesamiento pago** | `remote_spend` | **Solicitar** el inicio, reanudación o reintento de trabajos de procesamiento o investigación (`processing_start`, `processing_control` con `resume`/`retry`, `research_start`); `documents_process` también necesita este ámbito para las operaciones que pueden gastar. |
| **Navegar la web** | `web` | **Solicitar** que se abra una página o una búsqueda web en el Navegador integrado (`navegador_open`). Sin esta casilla la solicitud se rechaza con `forbidden_scope` antes de que aparezca ningún diálogo; con ella, cada página sigue necesitando tu aprobación. |

### Diálogo de aprobación humana

Ninguna acción destructiva, de importación, de sustitución de texto o de gasto remoto se ejecuta por orden directa del modelo:

- EntropIA pasa al frente y muestra quién realiza la solicitud, sobre qué elementos actúa y cuál es el impacto o alcance.
- El foco inicial está en **Rechazar** (y `Escape` rechaza); solo pulsar **Aprobar** (o **Borrar** en eliminaciones) ejecuta la acción.
- Cada aprobación es de **un solo uso**, queda atada a la revisión exacta del objeto o trabajo (si cambió mientras tanto, la ejecución se cancela con estado `failed`), **expira a los 10 minutos** y **no persiste tras reiniciar** la aplicación.

## Conexión rápida desde EntropIA

1. Abrir **Configuración → Asistentes** y activar **«Permitir asistentes externos»**.
2. En **«Conectar un asistente»**, elegir una de las tres vías:
   - **Un clic:** pulsar el botón del asistente, que muestra su nombre: **Claude Code**, **Codex**, **OpenCode**, **Pi**, **Antigravity**, **Gemini CLI / Code Assist**, **GitHub Copilot** o **Cursor**. EntropIA empareja un cliente de solo lectura y registra el servidor `entropia` en ese asistente (`automation/setup.rs`): usa `claude mcp add` o `codex mcp add`, o edita solo la entrada `entropia` del JSON de usuario del asistente (tabla abajo) y conserva el resto. Un asistente con archivo JSON se empareja solo si su carpeta ya existe; si no, el panel dice «no encontré … en esta computadora» (`not_found`). La edición cambia solo los bytes de la entrada `entropia` (o la agrega); el orden de las claves, el formato y los demás servidores quedan iguales byte a byte. Un archivo que no es JSON estricto (comentarios, JSONC), no es un objeto o repite una clave en la raíz, en la lista de servidores o en la entrada `entropia` se rechaza con `invalid_config` y queda idéntico byte a byte. El archivo se escribe solo si no cambió desde que se leyó: si otro programa lo modificó mientras tanto, queda como lo dejó ese programa, no se reintenta y el panel dice «… cambió su configuración mientras la editaba; no toqué nada. Probá conectar de nuevo.» (`config_changed`). Si el registro falla, revoca automáticamente el cliente recién creado. En un perfil de desarrollo (`ENTROPIA_DEV_PROFILE`) no se empareja.
   - **Cualquier asistente MCP:** escribir un nombre y pulsar **«Copiar instrucción para cualquier asistente»**. Genera una instrucción sin secretos con configuraciones JSON/TOML, comandos CLI y comando `--check` de verificación.
   - **Manual:** crear el cliente en la lista y copiar la línea generada por el panel (siempre con el ID `cl_...`, nunca con el token).

### Archivos que edita el botón de un clic

`args` es siempre `["--client", "cl_…"]`, más `["--profile", "<nombre>"]` cuando corresponde un perfil.

| Asistente | Archivo de usuario | Entrada `entropia` escrita | Verificado |
|---|---|---|---|
| OpenCode | `~/.config/opencode/opencode.json` | `mcp.entropia` = `{"type":"local","command":[…]}` | Linux y Windows |
| Pi | `$PI_CODING_AGENT_DIR/mcp.json`, si no `~/.pi/agent/mcp.json` | `mcpServers.entropia` = `{command, args}` | Linux y Windows |
| Antigravity | `~/.gemini/config/mcp_config.json` | `mcpServers.entropia` = `{command, args}` | Windows: `agy mcp list` lee la entrada |
| Gemini CLI / Gemini Code Assist (un solo archivo compartido) | `$GEMINI_CLI_HOME/.gemini/settings.json` (`GEMINI_CLI_HOME` es la raíz que contiene `.gemini`), si no `~/.gemini/settings.json` | `mcpServers.entropia` = `{command, args}` | Windows: `gemini mcp list` (0.74.1) lee la entrada; Gemini la activa solo en carpetas de confianza |
| GitHub Copilot | `$COPILOT_HOME/mcp-config.json`, si no `~/.copilot/mcp-config.json` | `mcpServers.entropia` = `{"type":"stdio", command, args, "tools":["*"]}` | Windows: `copilot mcp list` (Copilot CLI 1.0.129) lee la entrada |
| Cursor | `~/.cursor/mcp.json` | `mcpServers.entropia` = `{"type":"stdio", command, args}` | No verificado en Cursor; Windows: Grok Build (que lee `.cursor/mcp.json`) carga la entrada |

## Migración al arrancar a la copia estable del conector

En Windows, en cada arranque la aplicación copia el conector incluido a `~/.entropia/connector` (`automation/connector_copy.rs`) y reescribe solo el `command` de la entrada `entropia` para que nombre esa copia (`automation/config_migration.rs`). Revisa ocho configuraciones de usuario: Claude Code `~/.claude.json`, OpenCode `~/.config/opencode/opencode.json`, Codex `~/.codex/config.toml` y los archivos de Pi, Antigravity, Gemini, GitHub Copilot y Cursor de la tabla anterior. Reglas:

- Solo se toca la entrada `entropia`, y solo si su `command` apunta al conector de esta variante (el alias MSIX, la ruta incluida, una ruta MSIX de la misma familia o una generación copiada y verificada) y sus `args` llevan un `--client` emparejado. Las entradas con otra forma no se tocan (Antigravity, Gemini, Pi, Cursor: `type` ausente o `stdio`; Copilot: ausente, `stdio` o `local`).
- El archivo se escribe solo si no cambió desde que se leyó: si otro programa lo modificó, gana ese programa y no se reintenta.
- Una falla pasajera al abrir, bloquear o leer el archivo (por ejemplo, otro programa que lo tiene abierto) se reintenta, hasta 3 intentos. Una falla cuando la escritura ya empezó no se reintenta.
- Un archivo que no es JSON estricto (comentarios, JSONC) queda sin cambios. Si su texto no menciona `entropia` en ningún lado no puede apuntar a una copia, y la limpieza sigue. Si lo menciona, o una configuración no se puede leer (no es un archivo común, no es UTF-8, falla la lectura), en ese arranque no se limpian copias viejas del conector y el log dice qué asistente y qué archivo lo frenó (`connector copy cleanup skipped: …`, target `automation`, sin el contenido del archivo).
- Las copias viejas se borran solo cuando se leyeron todas las configuraciones y ninguna las nombra.
- Un perfil de desarrollo (`ENTROPIA_DEV_PROFILE`) nunca empareja ni migra.

No cubiertos:

- Claude Desktop: la instalación de la Store virtualiza su carpeta en Windows y la app reescribe el archivo mientras corre.
- Kiro: archivo estable, pero poco difundido; quedó fuera del conjunto elegido.
- Windsurf/Devin Desktop: movió su archivo este año y hay compilaciones con carpeta de configuración aislada.
- Cline: su archivo vive en el almacenamiento global de la extensión, que cambia según la variante de VS Code, y la documentación no da la ruta.
- Zed: la entrada vive en el `settings.json` de todo el editor, que admite comentarios; la ruta en Windows no está documentada.
- Amazon Q: su `mcp.json` está marcado como heredado y el formato está en transición.

- `mcp.json` de perfil de VS Code: VS Code lo dejó obsoleto; GitHub Copilot se alcanza por su propio `~/.copilot/mcp-config.json`.

Estos se emparejan a mano con una línea del panel.

### Ubicación y nombre del conector sidecar

Todos los instaladores oficiales incluyen el conector junto al ejecutable principal (ver [`crates/README.md`](../../crates/README.md#entropia-agent-connector)):

| Distribución | Nombre del ejecutable | Ubicación / invocación |
|---|---|---|
| Windows NSIS/MSI | `entropia-agent-connector.exe` (Lite) / `entropia-pro-agent-connector.exe` (Pro) | Junto al ejecutable en la carpeta de instalación. |
| Windows Microsoft Store (MSIX) | `entropia-agent-connector.exe` | Alias de ejecución `uap3:AppExecutionAlias` (ejecuta en contexto de paquete Store). |
| Linux `.deb` | `entropia-agent-connector` (Lite) / `entropia-pro-agent-connector` (Pro) | `/usr/bin/` (nombres distintos para permitir instalar Pro y Lite a la vez). |
| macOS `.app`/`.dmg` | `entropia-agent-connector` (Lite) / `entropia-pro-agent-connector` (Pro) | `EntropIA ….app/Contents/MacOS/`. |

En compilaciones locales (`pnpm exec tauri dev`), el conector no se empaqueta por defecto. Para compilarlo desde la raíz del repositorio:

```bash
node apps/desktop/scripts/build-agent-connector.mjs
# Con variante Pro:
node apps/desktop/scripts/build-agent-connector.mjs --variant pro
```

## Diagnóstico y pruebas en desarrollo

### Diagnóstico rápido con `--check`

El conector incluye un modo de verificación en una línea (tiempo límite de 15 s):

```bash
entropia-agent-connector --client cl_... --check
```

Errores más frecuentes reportados en `stderr` y en el resultado de `--check`:

- `app_absent`: EntropIA no está abierta, el interruptor está apagado o el proceso en el puerto no superó la prueba HMAC (en una llamada a herramienta; `initialize`, `tools/list` y `ping` se responden sin la aplicación, ver «Problemas conocidos»).
- `unauthorized` / `credential_missing`: cliente revocado o sin token en el llavero.
- `protocol_incompatible`: versión distinta de `entropia-agent/1` o falta `instanceKey`; actualizar aplicación y conector.
- `credential_insecure`: el archivo alternativo de tokens tiene permisos demasiado abiertos (corregir a `chmod 600` o reemparejar).
- `credential_store_unavailable`: el proceso del asistente no puede acceder al llavero (en Linux verificar `DBUS_SESSION_BUS_ADDRESS`; en Windows ejecutar desde la sesión de escritorio, no por SSH).

### Problemas conocidos

- **Con EntropIA cerrada, el asistente sigue mostrando «conectado».** Es lo previsto, no un estado viejo: con la aplicación cerrada el conector responde por sí mismo `initialize`, `tools/list` y `ping`, así que el asistente nunca marca el servidor como fallido ni hace falta reconectarlo. Sirve las últimas respuestas que dio la aplicación, guardadas en `agent-connector-snapshot-<client_id>.json` dentro del directorio de datos (se escribe en cada `initialize` y cada `tools/list` completo reales, también con `--check`; no contiene ninguna credencial), o una respuesta mínima y una lista de herramientas vacía si todavía no hay ninguna. El conector anuncia `tools.listChanged` y envía `notifications/tools/list_changed` cuando la aplicación vuelve con una lista distinta. Una llamada a una herramienta (`tools/call`) y cualquier otra solicitud con la aplicación cerrada siguen respondiendo `app_absent` (`-32001`, «abrí la aplicación…»); al abrir EntropIA la siguiente llamada funciona, sin reiniciar nada. `401`/`403`, los errores de credencial y `protocol_incompatible` siguen siendo errores. Si la lista parece corta, abrí EntropIA una vez con el asistente conectado (o ejecutá `--check`) para refrescar la instantánea.

### Notas conocidas en Windows

- **Escudos de red de antivirus:** desde v1.5.0 el conector prefiere el *named pipe* privado de Windows cuando figura en `agent-endpoint.json`, evitando interferencias sobre HTTP en `127.0.0.1`.
- **Sandboxing de antivirus:** en sistemas con análisis de binarios sin firmar (como Avast Autosandbox), el arranque del conector puede demorarse ~26 s. En clientes con tiempo límite corto (por ejemplo Codex, 10 s), aumentar `startup_timeout_sec = 60` o excluir la carpeta de instalación de EntropIA.

### Pruebas con perfil de desarrollo aislado (`ENTROPIA_DEV_PROFILE`)

No apuntar pruebas de desarrollo al archivo real. Ejecutar ambos lados con el mismo nombre de perfil:

```bash
# Terminal 1: aplicación en perfil aislado
cd apps/desktop
ENTROPIA_DEV_PROFILE=agents pnpm exec tauri dev

# Terminal 2: conector apuntando al mismo perfil (tras emparejar un cliente en la ventana)
cargo run --manifest-path crates/entropia-agent-connector/Cargo.toml -- --client cl_... --profile agents --check
```

## Catálogo de las 35 herramientas MCP implementadas

Verificadas directamente sobre `apps/desktop/src-tauri/src/automation/mcp.rs`. Todas rechazan campos desconocidos (`deny_unknown_fields`) y devuelven errores estructurados (`forbidden_scope`, `not_found`, `invalid_argument`, `unavailable`, `revision_conflict`).

### Lectura del archivo, la Biblioteca, el texto y el manual (13 herramientas)

| Herramienta | Ámbito | Aprobación en app | Propósito |
|---|---|---|---|
| `entropia_status` | `read` | No | Versión, variante (`pro`/`lite`), perfil activo, cliente conectado, recuentos del archivo y lista de herramientas. |
| `collections_list` | `read` | No | Lista paginada de colecciones ordenadas por nombre con su cantidad de ítems. |
| `items_list` | `read` | No | Lista paginada de ítems (opcionalmente filtrada por `collectionId`) con su revisión (`updatedAt`). |
| `items_get` | `read` | No | Detalle de un ítem: título, colección, metadatos, revisión y lista de archivos adjuntos (sin el texto). |
| `search_items` | `read` | No | Búsqueda léxica (FTS) sobre títulos, metadatos y texto indexado, ordenada por relevancia. |
| `documents_get_text` | `read` | No | Lectura por ventanas (`maxChars` hasta 20 000) del texto nativo, OCR o transcripción de un ítem, con `textHash` y rangos Unicode. |
| `search_passages` | `read` | No | Búsqueda de pasajes citables del corpus; `includeLibrary: true` agrega pasajes de la Biblioteca sincronizada y acepta juntos `zoteroLibraryType` + `zoteroLibraryId`. Sin esa opción, el resultado mantiene el formato actual. |
| `library_status` | `read` | No | Informa bibliotecas Zotero sincronizadas, recuentos de obras/pasajes y disponibilidad de una generación vectorial. |
| `library_works_list` | `read` | No | Lista obras con paginación (`offset`, `limit`), filtro `query`, orden `title`/`recent` y alcance opcional de biblioteca. |
| `library_works_get` | `read` | No | Lee metadatos de una obra del catálogo sin registrar apertura, abrir adjuntos, exponer rutas locales ni incluir anotaciones. |
| `jobs_list` | `read` | No | Lista paginada de trabajos de procesamiento por lotes, filtrable por estado. |
| `jobs_get` | `read` | No | Estado, progreso, `revision` y página de tareas de un trabajo de procesamiento concreto. |
| `manual_search` | `read` | No | Busca fragmentos ordenados por relevancia en el manual incluido y el mapa de pantallas; reutiliza el índice local del chat de ayuda. |

### Escritura e importación del corpus (9 herramientas)

| Herramienta | Ámbito | Aprobación en app | Propósito |
|---|---|---|---|
| `collections_create` | `local_write` | No | Crea una colección de forma idempotente mediante `requestId`. |
| `collections_update` | `local_write` | No | Renombra o actualiza la descripción de una colección verificando `revision` (`updatedAt`). |
| `collections_delete` | `local_write` | **Sí** | Solicita eliminar una colección completa con sus documentos, páginas, notas y anotaciones. |
| `items_update` | `local_write` | No | Actualiza título y/o metadatos de un ítem verificando `revision` y reindexando al instante. |
| `documents_index` | `local_write` | No | Reindexa manualmente un ítem en FTS con su título, metadatos y texto actuales. |
| `documents_text_update` | `local_write` | **Sí** | Propone sustituir el texto reconocido (nativo u OCR) de una página verificando `textHash` (conserva respaldo para «Restaurar original»; no aplica a transcripciones). |
| `import_sources_list` | `local_write` | No | Lista archivos importables (PDF, imagen, audio) de las carpetas autorizadas en **Configuración → Asistentes**; cada carpeta puede incluir subcarpetas opcionalmente. Los archivos anidados incluyen `relativePath`; `folder`, `subfolder`, `cursor` y `limit` permiten paginar más allá de 500 (límite predeterminado y máximo: 500 por página). |
| `documents_import` | `local_write` | **Sí** | Solicita importar de 1 a 200 archivos desde una carpeta de entrada autorizada a una colección, con deduplicación; acepta los `relativePath` de archivos anidados y siempre requiere aprobación. |
| `documents_delete` | `local_write` | **Sí** | Solicita eliminar de 1 a 200 documentos con sus archivos, páginas, notas y anotaciones. |

### Lotes, trabajos y aprobaciones (6 herramientas)

| Herramienta | Ámbito | Aprobación en app | Propósito |
|---|---|---|---|
| `processing_prepare` | `local_write` | No | Prepara un lote pausado (`ocr`, `embeddings`, `ner`, `triples`, `ocr_correction`, `summary`, `schema:<id>`) de forma idempotente (`requestId`). |
| `processing_set_priority` | `local_write` | No | Cambia a `background` (0), `high` (1) o `interactive` (2) la prioridad de un trabajo no terminal; usa `revision` opcional y devuelve el resumen de `jobs_get`. No crea trabajo ni lo inicia. |
| `documents_process` | `local_write`; `remote_spend` si la operación puede gastar | **Sí cuando queda listo** | Prepara una sola operación (`ocr`, `ocr_correction`, `summary` o `embeddings`) para un `itemId`; planifica hasta un límite, asigna prioridad interactiva y solicita la aprobación habitual de inicio. Si sigue `preparing`, devuelve el trabajo sin pedir aprobación. `requestId` hace idempotente el pedido y se conserva el preflight de clave de Lite. |
| `processing_start` | `remote_spend` | **Sí** | Solicita iniciar un trabajo preparado (`ready`) en la `revision` exacta devuelta por `jobs_get`. |
| `processing_control` | `local_write` / `remote_spend` | Solo `resume` y `retry` | `pause` y `cancel` aplican de inmediato (`local_write`); `resume` y `retry` requieren `remote_spend`, `revision` y aprobación en la app. |
| `approvals_status` | `read` | No | Consulta el estado de una solicitud de aprobación (`pending`, `approved`, `failed`, `rejected`, `expired`). |

### Investigación (4 herramientas)

| Herramienta | Ámbito | Aprobación en app | Propósito |
|---|---|---|---|
| `research_start` | `remote_spend` | **Sí** (`ResearchStart`) | Prevalida pregunta, colecciones/bibliotecas, presupuesto y modalidad, y abre un diálogo de aprobación en EntropIA antes de crear e iniciar la investigación. |
| `research_get` | `read` | No | Devuelve el estado de una investigación mapeado a estados MCP Tasks (`working`, `input_required`, `completed`, `failed`, `cancelled`), presupuesto, gate humano pendiente (`clarification_round` o `plan`) e informe opcional (`includeReport: true`). |
| `research_cancel` | `local_write` | No | Solicita cancelar una investigación activa o pausada (idempotente si ya está cancelada). |
| `research_export` | `read` | No | Exporta el informe final en `markdown`, `html` (`utf-8`) o `docx` (`base64`) con nombre sugerido, sin escribir en disco. |

### Navegador (1 herramienta)

| Herramienta | Ámbito | Aprobación en app | Propósito |
|---|---|---|---|
| `navegador_open` | `web` | **Sí** (`OpenPage`) | Solicita abrir una página (`url`) o una búsqueda web (`query`, con el buscador que eligió la persona) en el Navegador integrado; `newTab: true` la abre en una solapa nueva. Exige exactamente uno de `url` o `query`, rechaza direcciones locales o de red privada y esquemas distintos de `http(s)`. Declara `openWorldHint: true` (es la única herramienta que lo hace; las demás declaran `false`). No abre nada hasta que la persona aprueba el diálogo, que muestra la dirección. |

### Configuración de modelos y motores (2 herramientas)

| Herramienta | Ámbito | Aprobación en app | Propósito |
|---|---|---|---|
| `models_setup` | `read` (`status`) / `local_write` (`install`) | No | Solo Pro para instalación: consulta qué componentes locales están instalados (`runtime`, `llm`, `glm_ocr`, `paddle_vl`, `qwen_correct`, `embeddings`, `reranker`, `parakeet`, `llama_server`) o inicia la descarga en segundo plano de los faltantes. |
| `engines_setup` | `read` (`status`) / `local_write` (`set`) | No | Consulta dónde corre cada capacidad y qué APIs están activas; con `set` cambia motores locales (Pro) o enciende/apaga APIs (`openrouter`, `vercel`, `assemblyai`, `glm_ocr`, `zotero`) sin leer ni escribir jamás las claves secretas. |

### Solo para el chat de ayuda interno

El chat de ayuda de EntropIA usa este mismo servidor en proceso con el principal sintético **Ayuda** (`read`, `local_write` y `remote_spend`; no `web`). `manual_search` cuenta entre las 35 herramientas publicadas; el puente oculta su copia y el chat lo ofrece una sola vez, sin aprobación. En el chat de ayuda, `research_get` con `includeReport: true` y `research_export` exigen permiso de contenido («Buscar en mis documentos»). Dos herramientas tienen un comportamiento propio de ayuda:

- `documents_import` de ayuda (`help_documents_import`, en `automation/mcp.rs`; esquema en `help/mcp_bridge.rs`): acepta rutas completas escritas por la persona en el chat, en cualquier carpeta, no solo archivos de las carpetas de entrada autorizadas. La persona aprueba igualmente la lista de archivos. Nunca se sirve por HTTP ni por la tubería: cualquier otro llamador recibe `forbidden_scope`, de modo que los asistentes externos conservan la regla de las carpetas autorizadas.
- `navegador_open`: el chat usa su propia herramienta (`help/navegador_tool.rs`), que abre la página de inmediato porque la persona es quien escribe. La copia MCP del puente se oculta al modelo (`help/gate.rs`) y, sin el ámbito `web`, se rechazaría.

## Qué todavía no está expuesto por MCP

Las siguientes áreas de EntropIA **no tienen herramientas MCP implementadas** actualmente (algunas están planificadas para etapas futuras y otras excluidas por decisión de seguridad; véase el detalle completo en [INVENTORY.md](./INVENTORY.md)):

- **Escritura:** creación, edición, versiones, citas CSL, agente de redacción, exportación y publicación en `hlab.com.ar`.
- **Biblioteca Zotero:** ya están implementadas las lecturas `library_status`, `library_works_list`, `library_works_get` y la búsqueda opcional de pasajes desde `search_passages`; siguen pendientes la apertura de adjuntos, las anotaciones bidireccionales, el reprocesamiento y la sincronización de Biblioteca.
- **Chat RAG:** envío de preguntas (`rag_ask`) y gestión de conversaciones.
- **Agente de Investigación:** inicio, seguimiento y exportación de investigaciones por etapas.
- **Navegador integrado:** solo existe la apertura de páginas (`navegador_open`); no hay herramientas para pestañas, capturas, descargas, fuentes guardadas ni copia a Zotero.
- **Internet Archive:** búsqueda, resolución de identificadores e importación de PDFs.
- **Notas y anotaciones del corpus:** creación, edición y borrado de notas, temas y anotaciones (tampoco hay herramientas dedicadas de entidades, tripletas, grafo de relaciones o geocodificación fuera de preparar lotes).
- **Sincronización entre dispositivos:** gestión de cuenta, ejecución de sincronización, conflictos, dispositivos y manuscritos compartidos.
- **Copias de seguridad, diagnóstico y claves:** configuración/ejecución/restauración de copias de seguridad, lectura de logs, consultas SQL genéricas (`Query DB`) y lectura o escritura de claves API de proveedores.

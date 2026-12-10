# Documentación de EntropIA (español)

Este índice reúne toda la documentación vigente en español de **EntropIA Pro y Lite** (`v1.9.1+`) en un único punto de entrada, organizada por perfil de lectura.

## Ruta rápida

- **Usar la aplicación:** [README.md](./README.md) y [Manual de usuario](./manual/manual-usuario/manual-usuario.md) ([versión web publicada](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html)).
- **Conectar un asistente externo por MCP:** [integrations/agents/README.es.md](./integrations/agents/README.es.md).
- **Contribuir o compilar desde fuente:** [CONTRIBUTING.md](./CONTRIBUTING.md) y [ARQUITECTURA.md](./ARQUITECTURA.md).
- **Inspeccionar el esquema SQLite o depurar la base de datos:** [SQLite.md](./SQLite.md) y [DATABASE_DEBUGGING.md](./DATABASE_DEBUGGING.md).

## Usuarios finales

| Documento | Propósito | Notas |
|---|---|---|
| [README.md](./README.md) | Presentación general de EntropIA Pro y Lite, instalación y resumen de capacidades. | Punto de partida del repositorio. |
| [Manual-de-Uso.md](./Manual-de-Uso.md) | Acceso al manual publicado, estructura de fuentes y relación con la Ayuda embebida. | Enlaza las ediciones en español e inglés. |
| [manual/manual-usuario/manual-usuario.md](./manual/manual-usuario/manual-usuario.md) | Manual completo de usuario en español (21 capítulos y anexos). | Publicado en [versión web](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html); se compila dentro del binario para la Ayuda integrada. |
| [manual/manual-usuario/inventario-funciones-manual.md](./manual/manual-usuario/inventario-funciones-manual.md) | Inventario de funcionalidades cubiertas por el manual en Pro y Lite. | Mantiene paridad con los 21 capítulos del manual. |
| [manual/manual-usuario/preguntas-frecuentes.md](./manual/manual-usuario/preguntas-frecuentes.md) | Primeros pasos (10 entradas) y preguntas frecuentes (20 entradas) del chat de Ayuda local. | Su formato exacto está validado por `help::faq` en Rust. |
| [manual/manual-usuario/mapa-de-pantallas.md](./manual/manual-usuario/mapa-de-pantallas.md) | Mapa de pantallas y etiquetas visibles de la interfaz. | **Autogenerado** desde la interfaz; no editar a mano (ver [CONTRIBUTING.md](./CONTRIBUTING.md)). |
| [PRIVACY.md](./PRIVACY.md) | Política de privacidad, almacenamiento local, servicios externos y sincronización. | Aclara qué sale del equipo y qué permanece local. |
| [integrations/agents/README.es.md](./integrations/agents/README.es.md) | Guía en español para emparejar asistentes externos por MCP (Claude Code, Codex, OpenCode, Pi y otros). | Incluye el catálogo completo de las 24 herramientas MCP y sus límites. |
| [PROVEEDORES_LLM.md](./PROVEEDORES_LLM.md) | Proveedores LLM en coexistencia: OpenRouter y servidor OpenAI-compatible (interruptores, enrutamiento por flujo, migración y límites). | La edición en inglés es [PROVEEDORES_LLM.en.md](./PROVEEDORES_LLM.en.md). |

## Desarrollo y contribución

| Documento | Propósito | Alcance |
|---|---|---|
| [CONTRIBUTING.md](./CONTRIBUTING.md) | Requisitos, perfiles de desarrollo aislados, compilación Pro/Lite, validaciones y mantenimiento documental. | Flujo diario de ingeniería y apertura de PR. |
| [ARQUITECTURA.md](./ARQUITECTURA.md) | Arquitectura técnica completa: monorepo, IPC Tauri, SQLite, sincronización, IA local/remota y MCP. | Vista integral del sistema con diagrama de capas. |
| [apps/desktop/README.md](./apps/desktop/README.md) | Guía del paquete `@entropia-pro/desktop` (Svelte 5 + Vite 8 + Tauri 2). | Vistas, pestañas de Configuración, scripts y estructura de `src-tauri/`. |
| [packages/store/README.md](./packages/store/README.md) | Guía del paquete `@entropia/store` (esquema Drizzle ORM, 66 migraciones SQL, repositorios y búsqueda FTS5/difusa). | Capa de datos compartida y generadores de esquema. |
| [packages/ui/README.md](./packages/ui/README.md) | Guía del paquete `@entropia/ui` (tokens CSS, 7 temas, componentes Svelte 5 y pruebas de contrato). | Biblioteca de interfaz compartida. |
| [crates/README.md](./crates/README.md) | Guía de los 3 crates Rust independientes en `crates/`. | `vecscan`, `internet-archive` y `entropia-agent-connector`. |

## Base de datos y diagnóstico

| Documento | Propósito | Notas |
|---|---|---|
| [SQLite.md](./SQLite.md) | Arquitectura de SQLite, conexión del backend, 66 migraciones, autorizador de dos capas y tablas de sincronización. | Fuente de referencia sobre el archivo `entropia.sqlite`. |
| [DATABASE_DEBUGGING.md](./DATABASE_DEBUGGING.md) | Procedimientos de diagnóstico, consultas de inspección y recuperación de base de datos. | Uso junto con el explorador integrado (`Query DB`) y `sqlite3`. |
| [packages/store/src/migrations/NOTES.md](./packages/store/src/migrations/NOTES.md) *(en inglés)* | Registro histórico con el fundamento técnico de las migraciones SQL. | Referencia de diseño al añadir nuevas migraciones. |

## Sistema de diseño UI

| Documento | Propósito | Estado |
|---|---|---|
| [docs/GUIA_DISENO.md](./docs/GUIA_DISENO.md) | Guía viva del sistema de diseño: tokens, temas, tipografía, espaciado, iconografía y accesibilidad. | Vigente. |
| [docs/AUDITORIA_ESTILOS.md](./docs/AUDITORIA_ESTILOS.md) | Auditoría histórica de estilos y hallazgos originales de la interfaz. | Referencia histórica (los IDs de hallazgos son citados por pruebas). |
| [docs/PLAN_HOMOGENEIZACION.md](./docs/PLAN_HOMOGENEIZACION.md) | Plan histórico de 31 pasos ejecutado para homogeneizar la interfaz. | Referencia histórica (la numeración es citada por pruebas). |

## Empaquetado, releases, firma y licencias

| Documento | Propósito | Plataforma / Variante |
|---|---|---|
| [CODE_SIGNING.md](./CODE_SIGNING.md) | Estado actual de firma de binarios e instaladores, certificados y advertencias del SO. | Windows, macOS, Linux. |
| [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) | Licencias y avisos legales de dependencias, modelos y binarios redistribuidos. | Pro y Lite. |
| [apps/desktop/src-tauri/resources/README.md](./apps/desktop/src-tauri/resources/README.md) | Estructura de recursos empaquetados por Tauri y perfil `fixture` del instalador liviano. | Pro y Lite. |
| [apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md) | Ensamblado, verificación y mantenimiento del `runtime-pack` Python gestionado (CPU y CUDA). | Pro (`local-ml`). |
| [apps/desktop/src-tauri/resources/runtime-pack/windows-x86_64/ASSEMBLY_NOTES.md](./apps/desktop/src-tauri/resources/runtime-pack/windows-x86_64/ASSEMBLY_NOTES.md) | Notas específicas de ensamblado del `runtime-pack` para Windows x64. | Pro Windows x64. |
| [apps/desktop/src-tauri/resources/runtime-pack/linux-x86_64/ASSEMBLY_NOTES.md](./apps/desktop/src-tauri/resources/runtime-pack/linux-x86_64/ASSEMBLY_NOTES.md) | Notas específicas de ensamblado del `runtime-pack` para Linux x64. | Pro Linux x64. |

## Referencias técnicas solo en inglés

Los siguientes documentos técnicos permanecen únicamente en inglés y complementan la documentación anterior:

| Documento | Contenido |
|---|---|
| [AGENTS.md](./AGENTS.md) | Reglas operativas del repositorio, comandos sensibles, variantes y gotchas de compilación. |
| [integrations/agents/README.md](./integrations/agents/README.md) | Versión en inglés de la guía de asistentes externos por MCP. |
| [integrations/agents/PROTOCOL.md](./integrations/agents/PROTOCOL.md) | Contrato formal del protocolo `entropia-agent/1`, transporte, cabeceras, errores y auditoría. |
| [integrations/agents/INVENTORY.md](./integrations/agents/INVENTORY.md) | Matriz completa de operaciones del producto frente a herramientas MCP implementadas, planificadas o excluidas. |
| [apps/desktop/src-tauri/msix/README.md](./apps/desktop/src-tauri/msix/README.md) | Empaquetado y reempaquetado MSIX para Microsoft Store. |
| [apps/desktop/src-tauri/src/sync/derived_protocol.md](./apps/desktop/src-tauri/src/sync/derived_protocol.md) | Contrato de red del canal derivado `bibliography-derived-v1`. |
| [packages/store/src/migrations/NOTES.md](./packages/store/src/migrations/NOTES.md) | Notas de diseño por migración SQL. |

## Convenciones documentales del repositorio

- **Paridad bilingüe (`*.md` / `*.en.md`):** los archivos `*.md` en español son la fuente canónica para la documentación de usuario y operación en la raíz, el manual y `resources/`; sus equivalentes en inglés usan el sufijo `*.en.md` (por ejemplo, `README.md` y `README.en.md`). El `README` y el manual de usuario (incluido su inventario de funciones) tienen además ediciones en portugués (`*.pt.md`) y francés (`*.fr.md`). En `integrations/agents/`, el documento original es `README.md` (inglés) y su contraparte en español es [integrations/agents/README.es.md](./integrations/agents/README.es.md).
- **Archivos autogenerados:** [manual/manual-usuario/mapa-de-pantallas.md](./manual/manual-usuario/mapa-de-pantallas.md) se genera a partir de las cadenas reales de la interfaz con `pnpm --filter @entropia-pro/desktop help:screen-map` y se verifica en CI con `help:screen-map:check`. No debe editarse manualmente.
- **Carpeta `docs/`:** está ignorada en `.gitignore` excepto los tres archivos históricos/vigentes del sistema de diseño ya versionados (`GUIA_DISENO.md`, `AUDITORIA_ESTILOS.md` y `PLAN_HOMOGENEIZACION.md`). Toda nueva documentación versionada vive fuera de `docs/`.

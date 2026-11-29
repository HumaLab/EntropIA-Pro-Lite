# Actualización integral de la documentación en español

## Objetivo
Revisar, corregir, actualizar, reorganizar y ampliar toda la documentación del repositorio **exclusivamente en su versión en español**, alineándola con la implementación real vigente (`v1.9.1`, 66 migraciones SQL, 325 comandos Tauri, 13 vistas, 17 pestañas de Configuración en Pro / 14 en Lite y 24 herramientas MCP), sin modificar código fuente, configuraciones ni archivos en inglés (`*.en.md`).

## Problema y por qué importa
La auditoría integral frente al código reveló desactualizaciones acumuladas entre `1.7.1` y `1.9.1+`:
- Funcionalidades ya lanzadas seguían figurando como «próxima versión» (`README.md`, `PRIVACY.md`, `manual-usuario.md`, `inventario-funciones-manual.md`).
- Afirmaciones falsas o contradictorias frente al código (modelos por defecto de OpenRouter, HIP en Windows, `Resúmenes` por lotes solo remotos en Pro, búsqueda global ordenada por título, Biblioteca sin sincronización pese a `bibliography-derived-v1`, `--shadow-surface` vs `--shadow-highlight`, `Release` armando el runtime-pack en vez de `Build Runtime Pack`, `SQLite.md` detenido en `0065` con 10 tablas `sync_*` y 54 triggers en lugar de 13 y 57).
- Seis tablas Markdown rotas (12 filas desalineadas) en `inventario-funciones-manual.md`.
- Documentación dispersa sin índice maestro, sin guía de arquitectura en español, sin guía de contribución, sin guía MCP en español y sin READMEs por paquete/crate.

## Alcance autorizado y restricciones
- **Autorizado:** editar documentación existente en español y crear nuevos documentos en español en rutas trackeadas por git (fuera de `docs/`, que está en `.gitignore`; los 3 archivos ya trackeados en `docs/` se editan en su lugar).
- **Prohibido:** modificar código fuente, scripts, configuraciones (`.gitignore`, `package.json`, `Cargo.toml`, `tauri*.conf.json`, workflows, etc.) o documentación en inglés (`*.en.md`, `AGENTS.md`, `integrations/agents/{README,PROTOCOL,INVENTORY}.md`, `msix/README.md`, `derived_protocol.md`, `migrations/NOTES.md`). No editar `manual/manual-usuario/mapa-de-pantallas.md` (autogenerado). No tocar ni incluir en commits los archivos locales sin commitear heredados en el working tree (`.gitignore`, `apps/desktop/src-tauri/Cargo.lock`, `odd/plans/release-1.9.1.md`, `odd/reports/*`, `pendientes.md`).
- **Invariantes verificadas por tests/build:**
  - `runtime-packaging.test.ts`: substrings exactos en `README.md` (`runtime-pack`, `instalador liviano`), `resources/README.md` (`payload_profile: fixture`, `instalador liviano`), `runtime-pack/MAINTENANCE.md` (`--payload-root`, `assembly-summary.json`, `windows-x86_64`, `linux-x86_64`), `windows-x86_64/ASSEMBLY_NOTES.md` (`python/python.exe`, `resources/lib/pdfium.dll`), `linux-x86_64/ASSEMBLY_NOTES.md` (`python/bin/python3`, `resources/lib/libonnxruntime.so`).
  - `build_html.py` y `help/manual.rs`: exactamente `21` capítulos numerados (`<a id="capitulo-N..."></a>` + `## Capítulo N. ...`) + anexos, `## Índice` coherente, imágenes locales existentes, capítulo `¿Qué hago si…?` con `OpenRouter`.
  - `help/faq.rs`: exactamente `10` entradas en `## Primeros pasos` y `20` en `## Preguntas frecuentes`, exactamente `3` variantes separadas por `;`, pasos numerados (`1.`) y encabezados `Fuente: capítulo › sección` coincidentes exactos con `manual-usuario.md`.
  - Comentarios de tests de estilo: preservar los IDs de hallazgos de `docs/AUDITORIA_ESTILOS.md` y la numeración de los 31 pasos de `docs/PLAN_HOMOGENEIZACION.md`.

## Configuración de entrega y verificación
- **Rama:** `docs/actualizacion-documentacion-es` (creada desde `171da373`, elegida por el usuario).
- **Estrategia de entrega:** `exception-ok` (PR único con `size:exception`, con commits por unidad de trabajo; elección confirmada por el usuario; total acumulado ~2.400 líneas modificadas/agregadas en 25 archivos `.md` en español).
- **Modo RDD:** `off` (`clone-local: off`, verificado con `gentle-ai review mode status`).
- **Modo TDD:** `off` (trabajo estrictamente documental; verificación mediante suites automatizadas existentes que inspeccionan documentación + compilación HTML del manual + validador de enlaces/anclas/tablas).

## Lista de tareas

| ID | Unidad de trabajo | Ruta (ODD) | Estado | Evidencia / Commit |
|---|---|---|---|---|
| T1 | Documentación raíz y operación (`README.md`, `Manual-de-Uso.md`, `PRIVACY.md`, `CODE_SIGNING.md`, `THIRD_PARTY_NOTICES.md`) | delegated direct (writer trigger: 5 archivos no triviales) | done | `618d0015` (`runtime-packaging.test.ts` 16/16 passed; 0 errores de tabla) |
| T2 | Base de datos SQLite y diagnóstico (`SQLite.md`, `DATABASE_DEBUGGING.md`) | delegated direct (writer trigger: 2 archivos grandes) | done | `4f48d25b` (esquema `0066`, 13 `sync_*`, 19 tablas / 57 triggers; 0 errores de tabla) |
| T3 | Runtime-pack y recursos Tauri (`resources/README.md`, `runtime-pack/MAINTENANCE.md`, `linux-x86_64/ASSEMBLY_NOTES.md`, `windows-x86_64/ASSEMBLY_NOTES.md`) | delegated direct (writer trigger: 4 archivos) | done | `fda926b9` (`runtime-packaging.test.ts` 16/16 passed) |
| T4 | Sistema de diseño y auditoría UI (`docs/GUIA_DISENO.md`, `docs/AUDITORIA_ESTILOS.md`, `docs/PLAN_HOMOGENEIZACION.md`) | delegated direct (writer trigger: 3 archivos) | done | `b78dc8bc` (`prettier --check` passed; métricas verificadas contra `style-metrics.mjs`) |
| T5 | Manual de usuario en español (`manual/manual-usuario/manual-usuario.md`) | delegated direct (preparation trigger: 2.128 líneas) | done | `2b51525a` (21 capítulos + Anexo A, 54 anclas, 30 `Fuente:` y `build_html.py` verificados) |
| T6 | Inventario de funciones y Preguntas frecuentes (`manual/manual-usuario/inventario-funciones-manual.md`, `manual/manual-usuario/preguntas-frecuentes.md`) | delegated direct (writer trigger: 2 archivos; depende de T5) | done | `71c22055` (6 tablas reparadas, 173/173 enlaces verificados, `cargo test --lib help::` 209/209 passed) |
| T7 | Nueva documentación en español (`DOCUMENTACION.md`, `ARQUITECTURA.md`, `CONTRIBUTING.md`, `integrations/agents/README.es.md`, `apps/desktop/README.md`, `packages/store/README.md`, `packages/ui/README.md`, `crates/README.md`) | delegated direct (writer trigger: 8 archivos nuevos) | done | `2d218573` (82/82 enlaces y anclas verificados; 0 errores de tabla) |

## Criterios de aceptación
- [x] Todos los hechos documentados se corresponden con la implementación real en `v1.9.1+` sin inventar funciones inexistentes.
- [x] Cero modificaciones a código fuente, configuraciones o documentación en inglés (`*.en.md`).
- [x] Todos los chequeos automatizados (`runtime-packaging.test.ts`, `help-screen-map.test.ts`, `help.test.ts`, `help:screen-map:check`, `cargo test --lib help::`, `build_html.py`, validación de enlaces/anclas/tablas) pasan en verde.
- [x] Cada unidad de trabajo T1–T7 cerró con su commit Conventional Commit en `docs/actualizacion-documentacion-es`, dejando intactos los archivos locales ajenos del working tree.

## Evidencia de verificación final
- `pnpm --filter @entropia-pro/desktop test -- src/lib/runtime-packaging.test.ts src/lib/help-screen-map.test.ts src/lib/help.test.ts`: **3 archivos, 64/64 tests passed**.
- `pnpm --filter @entropia-pro/desktop help:screen-map:check`: **`manual/manual-usuario/mapa-de-pantallas.md al día`**.
- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib help::`: **209/209 passed; 0 failed**.
- `python manual/manual-usuario/build_html.py --out .tmp/manual-check` (limpiado tras la prueba): **exit 0** (`manual-usuario.html` 22 capítulos, `inventario-funciones-manual.html` 11 secciones, más ediciones `.en.html` intactas).
- Auditoría de enlaces relativos, anclas `#`, imágenes, estructura de tablas y alcance (`171da373..HEAD`): **25 archivos `.md` en español, 0 archivos de código/configuración/`.en.md`, 0 enlaces rotos, 0 tablas rotas**.

## Progreso y siguiente paso
- **Progreso:** Todas las unidades T1–T7 y la verificación integral están completas y en verde en `docs/actualizacion-documentacion-es`.
- **Siguiente paso:** Revisión por parte del usuario y apertura de PR único (`size:exception`) o sincronización futura de los equivalentes en inglés (`*.en.md`) si se desea.

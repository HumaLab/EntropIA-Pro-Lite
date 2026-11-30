# Crates Rust independientes (`crates/`)

Esta carpeta aloja **tres crates Rust independientes** que **no forman parte de un Cargo workspace raíz**: cada uno se compila y prueba de forma aislada con su propio `Cargo.toml` (y, cuando corresponde, su propio `Cargo.lock`) y es consumido desde `apps/desktop/src-tauri` o empaquetado como binario sidecar.

| Crate | Tipo | Rol principal | Dependencias externas |
|---|---|---|---|
| [`vecscan`](#vecscan) | Biblioteca | Escáner cuantizado de similitud coseno en memoria para búsqueda de pasajes de Biblioteca. | **Cero** (`[dependencies]` vacío). |
| [`internet-archive`](#internet-archive) | Biblioteca | Cliente HTTP de Internet Archive con política estricta de red y verificación de PDFs/imágenes. | `reqwest` (`rustls-tls`), `lopdf`, `sha2`, `md-5`, `tokio`, `url`, etc. |
| [`entropia-agent-connector`](#entropia-agent-connector) | Binario + biblioteca | Conector sidecar `stdio` ↔ loopback HTTP/*named pipe* para asistentes externos por MCP. | `tokio`, `reqwest`, `keyring`, `sha2`, `getrandom`, `hyper` (Windows). |

## `vecscan`

Ruta: `crates/vecscan/` (`edition = "2021"`, `rust-version = "1.92"`).

- **Propósito:** acelera la búsqueda semántica sobre pasajes de la Biblioteca Zotero manteniendo en memoria una matriz cuantizada en `int8` (`QuantMatrix`) con un factor de escala por fila (~1 KiB por vector de 1024 dimensiones en lugar de 4 KiB).
- **Flujo en dos fases:** `QuantMatrix::scan()` selecciona una lista corta mediante producto punto entero vectorizado (con filtro opcional por grupo); el llamador reordena exactamente la lista corta contra los blobs `f32` originales mediante `unit()` y `unit_similarity_blob()`.
- **Optimización en debug:** el crate es deliberadamente compacto y no genérico para que la aplicación lo compile con `opt-level = 3` incluso en perfiles de desarrollo (`[profile.dev.package.vecscan]`).

```bash
cargo test --manifest-path crates/vecscan/Cargo.toml
```

## `internet-archive`

Ruta: `crates/internet-archive/` (`edition = "2021"`, `rust-version = "1.92"`, propio `Cargo.lock`).

- **Propósito:** encapsula la integración con Internet Archive: resolución de identificadores (`resolve.rs`), búsqueda avanzada (`search.rs`), metadatos y disponibilidad de PDFs (`item.rs`), descarga reanudable con límites y reintentos (`download.rs`), verificación de PDFs/imágenes descargados (`verify.rs`, usando `lopdf`, `sha2` y `md-5`) y trazabilidad de procedencia (`provenance.rs`).
- **Política estricta de red (`policy.rs`):** en producción solo permite `https://archive.org` y `https://*.archive.org`, valida que cada IP resuelta sea pública (reflejando `url_policy.rs` del backend), fija la dirección validada por solicitud para prevenir *DNS rebinding*, sigue redirecciones manualmente (máximo 5) con revalidación y limita tamaños de respuesta (4 MiB en búsquedas, 16 MiB en metadatos) y tiempos de espera (10 s conexión / 30 s total).
- **Feature opcional:** `test-support` habilita utilidades de prueba para la aplicación de escritorio.

```bash
cargo test --manifest-path crates/internet-archive/Cargo.toml
```

## `entropia-agent-connector`

Ruta: `crates/entropia-agent-connector/` (`edition = "2021"`, `rust-version = "1.92"`, propio `Cargo.lock`).

- **Propósito:** puente ligero `stdio` ↔ MCP Streamable HTTP (`127.0.0.1` o *named pipe* privado en Windows) lanzado por asistentes externos (Claude Code, Codex, OpenCode, Pi u otros clientes MCP).
- **Seguridad y diagnóstico:**
  - Lee `agent-endpoint.json` bajo `com.entropia.shared` (o `dev-profiles/<nombre>` con `--profile`, o `ENTROPIA_DATA_DIR`), valida el protocolo `entropia-agent/1` y verifica la prueba **HMAC-SHA256** por arranque (`proof.rs`).
  - Obtiene el token del cliente desde el llavero del SO (`keyring_source.rs`; en Linux detecta el bus D-Bus de sesión en `session_bus.rs`) o desde el archivo alternativo protegido, nunca desde la configuración del asistente.
  - Emite exclusivamente mensajes JSON-RPC en `stdout` y envía todo diagnóstico a `stderr`.
  - Incluye `--check` (con `--client <id>`) para diagnosticar la conexión en una línea en un máximo de 15 s.
- **Compilación y empaquetado:** se compila para los instaladores mediante `node apps/desktop/scripts/build-agent-connector.mjs` (o `pnpm connector:build`), generando `entropia-agent-connector` (Lite) o `entropia-pro-agent-connector` (Pro) junto al overlay Tauri correspondiente.

```bash
# Ejecutar pruebas del conector
cargo test --manifest-path crates/entropia-agent-connector/Cargo.toml

# Compilar el sidecar para el host actual
pnpm connector:build
```

## Documentación relacionada

- [ARQUITECTURA.md](../ARQUITECTURA.md) — cómo se integran los tres crates en el backend Rust.
- [integrations/agents/README.es.md](../integrations/agents/README.es.md) — guía completa de uso y diagnóstico de `entropia-agent-connector`.
- [integrations/agents/PROTOCOL.md](../integrations/agents/PROTOCOL.md) *(en inglés)* — especificación formal de `entropia-agent/1`.
- [CONTRIBUTING.md](../CONTRIBUTING.md) — flujo de compilación y pruebas del repositorio.
- [DOCUMENTACION.md](../DOCUMENTACION.md) — índice maestro de documentación en español.

# `@entropia/store`

Capa de persistencia compartida de EntropIA: define el esquema **Drizzle ORM** sobre SQLite, contiene las **66 migraciones SQL** canónicas, expone los repositorios de dominio y ofrece búsqueda léxica **FTS5** y coincidencia difusa.

## Responsabilidades clave

- **Fuente única de migraciones SQL:** los archivos `src/migrations/0001_*.sql` a `0066_*.sql` son la autoridad del esquema.
  - En ejecución real, **el backend Rust aplica las migraciones al arrancar** (`apps/desktop/src-tauri/src/db/migrations.rs`) antes de montar la interfaz.
  - En el renderer, `runMigrations()` (`src/runner.ts`) funciona únicamente como compuerta de verificación; `applyMigrations()` queda reservado para pruebas y herramientas locales.
- **Cliente Drizzle sobre IPC (`src/client.ts`):** adapta el transporte `DbClient` (`select`, `execute`, transacciones) para que el frontend opere contra SQLite a través de los comandos Tauri validados por el autorizador de dos capas.
- **Repositorios de dominio (`src/repos/`):** 15 repositorios integrados en `initStore()` / `StoreApi` (`src/repos/store.ts`, 16 archivos en total):
  - `collection.repo.ts`, `item.repo.ts`, `asset.repo.ts`, `asset-process-event.repo.ts`
  - `extraction.repo.ts`, `layout.repo.ts`, `transcription.repo.ts`
  - `note.repo.ts`, `annotation.repo.ts`, `topic.repo.ts`
  - `entity.repo.ts`, `entity-alias.repo.ts`, `triple.repo.ts`
  - `fts.repo.ts`, `rag-chunk.repo.ts`
- **Búsqueda léxica y difusa:** `FtsRepo` y `sanitizeFts5Query()` (`src/repos/fts.repo.ts`) encapsulan consultas seguras contra SQLite FTS5; `src/fuzzy.ts` implementa búsqueda tolerante a errores tipográficos y normalización de cadenas.

## Scripts del paquete (`package.json`)

| Script | Comando | Propósito |
|---|---|---|
| `generate-migrations` | `node scripts/generate-migrations.mjs` | Regenera `src/migrations.generated.ts` a partir de `src/migrations/*.sql`. |
| `export-schema` | `node scripts/export-schema.mjs` | Exporta el esquema efectivo de SQLite desde las migraciones. |
| `export-schema-canonical` | `node scripts/export-schema-canonical.mjs` | Genera/actualiza el volcado canónico usado en pruebas de contrato (`schema-canonical.ts`). |
| `seed-synthetic-collection` | `node scripts/seed-synthetic-collection.mjs` | Crea una colección sintética para pruebas de rendimiento y validación. |
| `typecheck` | `tsc --noEmit` | Comprobación de tipos TypeScript. |
| `lint` | `eslint src --max-warnings 0` | Verificación de estilo con cero advertencias. |
| `test` | `vitest run` | Pruebas unitarias en entorno `node` (integridad de migraciones, esquema canónico, búsqueda difusa y repositorios). |

## Flujo habitual de validación

```bash
pnpm --filter @entropia/store typecheck
pnpm --filter @entropia/store lint
pnpm --filter @entropia/store test
```

> Nunca modificar una migración SQL ya publicada. Cualquier cambio de esquema requiere un archivo nuevo `0067_*.sql`, regenerar `migrations.generated.ts` con `pnpm --filter @entropia/store generate-migrations`, documentar el fundamento en `src/migrations/NOTES.md` y verificar su aplicación en Rust con un perfil `ENTROPIA_DEV_PROFILE`.

## Documentación relacionada

- [SQLite.md](../../SQLite.md) — arquitectura completa de la base de datos, autorizador y tablas `sync_*`.
- [DATABASE_DEBUGGING.md](../../DATABASE_DEBUGGING.md) — inspección, diagnóstico y recuperación.
- [src/migrations/NOTES.md](./src/migrations/NOTES.md) *(en inglés)* — notas históricas y decisiones de diseño por migración.
- [ARQUITECTURA.md](../../ARQUITECTURA.md) — relación con el backend Rust y la sincronización.
- [DOCUMENTACION.md](../../DOCUMENTACION.md) — índice maestro de documentación en español.

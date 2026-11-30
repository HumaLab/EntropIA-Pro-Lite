# `@entropia/ui`

Biblioteca compartida de interfaz en **Svelte 5** para EntropIA: centraliza los **tokens CSS de diseño**, los **7 temas visuales**, los componentes reutilizables de edición y visualización documental, y las pruebas automatizadas de contrato visual y serialización.

## Tokens de diseño y temas (`src/tokens/`)

El archivo [`src/tokens/tokens.css`](./src/tokens/tokens.css) (exportado como `@entropia/ui/tokens`) define variables semánticas de color, superficies, bordes, tipografía, espaciado, radios y sombras con cumplimiento WCAG AA (`>= 4.5:1`).

- **7 temas integrados:** tema oscuro por defecto (`:root`) + `dim`, `light`, `lite`, `paper`, `forest` y `vivid` (`:root[data-theme='...']`).
- **Modos de contraste:** cada tema admite variantes `data-contrast='soft'` y `data-contrast='high'`.

## Componentes principales (`src/components/`)

| Categoría | Componentes destacados |
|---|---|
| Iconografía y controles base | `ActionIcon` (puerta única hacia `@tabler/icons-svelte-runes`), `Button`, `IconButton`, `Input`, `NumberField`, `Textarea`, `Checkbox`, `RadioGroup`, `Switch`, `SelectTrigger`, `Tabs`, `ToolbarMenu`, `Tooltip`, `Dialog`, `ConfirmDialog`, `Disclosure`, `Panel`, `Card`, `StatusBadge`, `ProgressBar`, `Portal`, `ResizeHandle`, `SearchBar`, `SearchClearButton`. |
| Editores de texto rico (Tiptap 3) | `WritingEditor` (manuscritos con citas CSL, notas al pie, tablas, sugerencias revisables e historial por sección) y `NoteEditor` (notas enriquecidas con soporte de dictado). |
| Visores y anotación documental | `DocumentViewer` (imágenes y PDFs con edición de cajas de layout), `PdfMarkup` (capas de marcado y miniaturas), `AnnotationToolbar`, `AudioPlayer`, `Dictation`. |
| Entidades, mapas y colecciones | `EntityViewer`, `MapViewer` (Leaflet), `MetadataEditor`, `TopicEditor`, `CollectionCard`, `ItemCard`, `VirtualGrid`. |

### Reglas críticas de mantenimiento

- **Iconos exclusivamente por `ActionIcon`:** ninguna otra parte del monorepo puede importar `@tabler/icons-svelte-runes` directamente. Añadir iconos nuevos en `ACTION_ICON_NAMES` y `ActionIcon.svelte`.
- **Dependencias de Tiptap y Leaflet:** versionadas desde el `catalog:` de `pnpm-workspace.yaml` y redeclaradas en `apps/desktop/package.json` + `optimizeDeps.include` en `apps/desktop/vite.config.ts` para evitar una doble carga de `prosemirror-state`.

## Pruebas de contrato, serialización y accesibilidad

Además de las pruebas unitarias por componente, `@entropia/ui` mantiene salvaguardas automáticas en `vitest` (`happy-dom`):

| Suite | Qué garantiza |
|---|---|
| `WritingEditor/serialization-golden.test.ts` | Congela el formato JSON canónico de manuscritos (compatibilidad con versiones previas y sincronización). |
| `NoteEditor/__tests__/note-serialization-golden.test.ts` | Congela el HTML serializado de notas sincronizadas. |
| `components/__tests__/contrast-floor.test.ts` | Verifica que todas las combinaciones de texto y fondo superen el contraste mínimo en los 7 temas. |
| `components/__tests__/visual-contract.test.ts` | Comprueba cumplimiento de tokens y prohibición de estilos ad hoc regresivos. |
| `components/__tests__/control-block-size.test.ts` y `inline-overflow.test.ts` | Verifica alturas homogéneas de controles y ausencia de desbordamientos horizontales. |

## Scripts del paquete (`package.json`)

```bash
pnpm --filter @entropia/ui typecheck   # svelte-check --fail-on-warnings
pnpm --filter @entropia/ui lint        # eslint src --max-warnings 0
pnpm --filter @entropia/ui test        # vitest run (happy-dom)
```

## Documentación relacionada

- [docs/GUIA_DISENO.md](../../docs/GUIA_DISENO.md) — guía viva del sistema de diseño.
- [docs/AUDITORIA_ESTILOS.md](../../docs/AUDITORIA_ESTILOS.md) y [docs/PLAN_HOMOGENEIZACION.md](../../docs/PLAN_HOMOGENEIZACION.md) — referencias históricas citadas por los tests de estilo.
- [CONTRIBUTING.md](../../CONTRIBUTING.md) — reglas de código, catálogo Tiptap y validaciones.
- [DOCUMENTACION.md](../../DOCUMENTACION.md) — índice maestro de documentación en español.

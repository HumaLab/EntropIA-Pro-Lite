# Manual de uso — EntropIA Pro y Lite

**English:** [Manual-de-Uso.en.md](./Manual-de-Uso.en.md)

El manual de usuario cubre ambas variantes (**EntropIA Pro** y **EntropIA Lite**) y se publica en GitHub Pages:

- **Español:** [humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html)
- **Inglés:** [humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.en.html](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.en.html)

Este archivo actúa únicamente como punto de entrada para evitar duplicar contenido y prevenir contradicciones.

## Fuentes canónicas en español

Toda la documentación de usuario en español reside en `manual/manual-usuario/`:

| Archivo | Propósito | Mantenimiento |
| --- | --- | --- |
| [`manual/manual-usuario/manual-usuario.md`](./manual/manual-usuario/manual-usuario.md) | Manual completo de usuario en español (21 capítulos y anexos). | Editar aquí para corregir o ampliar la guía y mantener sincronizada su contraparte inglesa (`manual-usuario.en.md`), ya que comparten estructura, anclas e imágenes. |
| [`manual/manual-usuario/inventario-funciones-manual.md`](./manual/manual-usuario/inventario-funciones-manual.md) | Inventario de funcionalidades documentadas en el manual (Pro y Lite). | Actualizar junto con los cambios del manual. |
| [`manual/manual-usuario/preguntas-frecuentes.md`](./manual/manual-usuario/preguntas-frecuentes.md) | Primeros pasos y preguntas frecuentes que alimentan las respuestas locales deterministas del chat de ayuda integrado. | Respetar la estructura de variantes, pasos numerados y encabezados `Fuente: capítulo › sección` coincidentes con el manual. |
| [`manual/manual-usuario/mapa-de-pantallas.md`](./manual/manual-usuario/mapa-de-pantallas.md) | Mapa de pantallas autogenerado a partir de las cadenas reales de la interfaz. | No editar a mano; regenerar o validar con `pnpm --filter @entropia-pro/desktop help:screen-map:check`. |

## Ayuda integrada en la aplicación

El chat de ayuda dentro de EntropIA utiliza la edición en español compilada en cada versión (`manual-usuario.md`, `preguntas-frecuentes.md` y `mapa-de-pantallas.md`). Cualquier actualización realizada en estas fuentes se refleja automáticamente en la ayuda de la siguiente versión publicada.

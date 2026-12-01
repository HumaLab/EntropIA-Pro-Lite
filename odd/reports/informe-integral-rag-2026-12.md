# Informe integral RAG/agente: resultados de la implementación (2026-12-01)

Plan de origen: `Informe_integral_EntropIA_diagnostico_investigacion_pruebas_implementacion.md`.
Seguimiento: `odd/tasks/informe-integral-rag.md`.

Todas las pruebas corren sobre bases SQLite sintéticas creadas por los tests;
ninguna toca el archivo real (§7.3).

## 1. Estado de cada hipótesis

| Hipótesis | Estado | Prueba repetible | Corrección |
|---|---|---|---|
| H1 caché de chunks desactualizada | **Confirmada** | `EntropIA-Agent/tests/frescura_cache.rs` (5 casos) y `tests/investigacion.rs::un_trabajo_nuevo_ve_el_corpus_actual_y_declara_su_revision`. Con el código anterior fallan los 5. | HumaLab/EntropIA-Agent#7 |
| H2 cobertura parcial (páginas sin chunks invisibles) | **Confirmada** | `tests/cobertura_paginas.rs` (5 casos) y `tests/investigacion.rs::con_paginas_sin_chunks_el_trabajo_recupera_la_pagina_sin_procesar` | HumaLab/EntropIA-Agent#8 (opcional, apagado por defecto) |
| H3 deriva de parámetros/espacio | **Confirmada en un punto** (espacio de embeddings); el resto son divergencias documentadas, no defectos | `tests/espacio_embeddings.rs` (3 casos) y el guardia cruzado `research.rs::el_motor_consulta_en_el_espacio_canonico_de_embeddings` | HumaLab/EntropIA-Agent#9 |
| Fallback de reranking invisible (IMP-03) | **Confirmado** por código: el reranker devolvía el orden RRF sin decirlo y la línea base lo promediaba como reranking | `rag/reranker.rs::a_lite_rerank_without_key_says_it_fell_back_and_keeps_the_rrf_order`, `rag/baseline.rs::aggregate_leaves_rerank_fallbacks_out_of_the_reranked_mean_and_measures_no_answer_cases` | PR del escritorio |
| Contradicción falsa entre fuentes de distinta fecha (E6) | **Hipótesis**: el verificador no recibía la fecha; se corrigió la entrada, el efecto sobre el modelo requiere corrida real | `tests/verificador_fechas.rs`, `tests/investigacion.rs::la_fecha_del_documento_llega_al_verificador_junto_a_la_cita` | HumaLab/EntropIA-Agent#10 |

### H1: detalle

Con la caché anterior, un trabajo de investigación nuevo:

- no veía un chunk recién creado;
- leía el texto viejo de un OCR corregido;
- seguía recibiendo, por la pierna vectorial, un chunk ya borrado;
- recibía un chunk movido a otra colección fuera del recorte del trabajo (fuga de alcance).

Decisión IMP-01: **invalidación global por revisión**, no instantánea por
trabajo. La pierna léxica (FTS5) lee la base viva, así que una instantánea del
contenido no podría fijarla y daría una mezcla de dos estados. La revisión es
un hash de los campos de `rag_chunks` que afectan la recuperación (texto,
vector, espacio, colección, rango). Cada evento `query` del trabajo registra
`corpus_revision` y el informe lista `retrieval_calls.corpus_revisions`: si el
corpus cambia durante un trabajo, queda declarado.

Reversión: revertir el commit 61906e1 del agente.

### H2: detalle

Una página con texto extraído o transcripto pero sin chunks no era
recuperable por el agente. Nuevo parámetro `paginas_sin_chunks` (por defecto
`false`): suma una pierna léxica por página sobre `fts_items`, respetando el
recorte de colecciones y la lista de exclusión; la evidencia declara
`retrieval_unit: "page"`. Apagado por defecto, como pide §6.

Pendiente: el formulario de parámetros del escritorio todavía no muestra el
campo. Ya hace el viaje de ida y vuelta como booleano
(`research.ts`, `scalarFromText`), pero exponerlo es un cambio visual que
necesita revisión en la app.

### H3: comparación de configuración chat vs. agente

| Aspecto | Chat del escritorio | Agente de investigación | Juicio |
|---|---|---|---|
| Espacio de embeddings | filtra por modelo, contrato y dimensiones | comparaba con cualquier vector | **Defecto, corregido** (#9). Los chunks de otro espacio solo entran por la pierna léxica y la degradación lo declara |
| Fragmentos por pierna | 24 | 24 (`LEG_K`) | igual |
| Fusión | RRF k=60, límite 40 | RRF k=60 | igual |
| Profundidad de rerank | 16 | 16 | igual |
| Texto que ve el reranker | ventana centrada en los términos de la consulta | cabeza del chunk (1600 caracteres) | divergencia; puede cambiar el orden en chunks largos. Se documenta, no se iguala sin medirla |
| Resultados finales | `top_k` 6 | `retrieval_limit` del trabajo | distinto por diseño |
| Búsqueda léxica | con tolerancia de escritura | términos exactos plegados | divergencia documentada |
| Proveedor en Pro | rerank local | siempre OpenRouter | divergencia; la línea base de Pro con rerank local no está medida (límite declarado) |

## 2. Reranking efectivo y preguntas sin respuesta (IMP-03, §7.3)

- `RerankOutcome` (`reranked` / `skipped` / `fallback` con motivo) en Lite y Pro.
- El chat agrega la degradación `rerank_fallback` cuando cae al orden RRF.
  Todavía no se muestra en pantalla (`retrievalDegradation` está marcado F4).
- La línea base excluye del promedio de reranking los casos con fallback
  (`reranked_cases`, `rerank_fallback_cases`) y mide las preguntas sin
  respuesta aparte: `no_answer_retrieval.sources_delivered_rate`, la cota
  superior de la tasa de falso apoyo. La tasa de falso apoyo real y la de
  abstención correcta se miden sobre la respuesta final, que esta línea base
  no genera: queda para una corrida con modelo.

## 3. Fases 3–5

No se construyeron. Ventanas temporales, subconsultas TRACE, inspector visual
y MCP/ACP necesitan decisiones de producto y corpus reales para medir si
mejoran algo. El plan exige que entren aislados y apagados por defecto; sin
una medición previa, sumarlos ahora agregaría superficie sin evidencia.

## 4. Experimentos que necesitan datos reales

E1–E7 piden corridas contra el corpus del usuario y llamadas a la API. Los
mecanismos para medirlas quedaron listos (revisión por paso, unidad de
recuperación, desenlace del rerank, métricas sin respuesta), pero las corridas
no se hicieron: requieren un perfil de desarrollo con una copia del archivo y
claves, y el plan prohíbe tocar el archivo real.

## 5. Observaciones laterales

- `cliente_llm` (agente): un test con servidor HTTP simulado falló una vez
  bajo carga paralela; 0 fallas en 15 corridas aisladas y en 3 corridas
  completas. Es preexistente y de temporización, no de estos cambios.
- La rama del escritorio depende del pin del agente que incluya #9: el guardia
  cruzado importa `entropia_agent::embeddings::{MODELO, CONTRATO}`.
- `automation::mcp_tests` y `automation::server` (escritorio): 74 tests fallan
  en esta máquina con `Invalid chunk size line: missing size digit` al leer
  la respuesta del servidor de loopback. Fallan igual en `main` sin estos
  cambios (comprobado en un worktree aparte), así que es del entorno local o
  preexistente; CI dirá si también ocurre allí.

# Informe integral: diagnóstico RAG/agente (Fases 0–5)

Objetivo: implementar el plan del informe integral (S:\Descargas\Informe_integral_EntropIA_...md) con pruebas de punta a punta. Repos: EntropIA-Agent y EntropIA-Pro-Lite. Entrega: una rama + PR por unidad. Runner: `cargo test` (agente), `cargo test` en `apps/desktop/src-tauri` (desktop, Lite por defecto).

## Specs

- S1 "Reproducir H1/H2/H3: caché, cobertura parcial, divergencias de ranking." Ningún defecto se registra como confirmado sin prueba repetible.
- S2 "Corregir solo problemas confirmados" con cambios mínimos, tests y plan de reversión.
- S3 IMP-01: decisión explícita antes de E1: "invalidación global de la caché o instantánea de contenido por trabajo"; cada trabajo registra la revisión de contenido observada por paso.
- S4 IMP-03 / 7.3: "Registrar por consulta si el reranking se ejecutó o cayó al orden RRF"; preguntas sin respuesta con "tasa de falso apoyo" y "tasa de abstención correcta".
- S5 IMP-02: "Fallback por asset con referencias y filtros consistentes", solo si H2 se confirma.
- S6 Fases 3–4 (temporal, TRACE, visión, MCP/ACP): "aislados, desactivados por defecto y reversibles".
- S7 Ninguna prueba muta el archivo real: perfil aislado / bases sintéticas.

## Tasks

| ID | Specs | Ruta | Estado | Evidencia |
|----|-------|------|--------|-----------|
| T1 | S1,S2,S3 H1 caché | inline | hecho | EntropIA-Agent 61906e1, PR HumaLab/EntropIA-Agent#7 |
| T2 | S1,S5 H2 cobertura | inline | hecho | EntropIA-Agent ccd4ba6, PR HumaLab/EntropIA-Agent#8 |
| T3 | S4 reranking efectivo + sin respuesta | inline | hecho | escritorio rag/reranker.rs, commands.rs, baseline.rs (PR del escritorio) |
| T4 | S1 H3 parámetros | inline | hecho | EntropIA-Agent 0c96c8a, PR HumaLab/EntropIA-Agent#9; guardia cruzado en research.rs |
| T4b | E6 fechas al verificador | inline | hecho | EntropIA-Agent 78e1a97, PR HumaLab/EntropIA-Agent#10 |
| T5 | S6 fases 3–5 | — | no construido | sin medición previa; ver informe §3 |

## Log

- L1 (2026-12-01) Usuario: "implementar este plan, con testeo de punta a punta paso a paso, me voy a dormir, mañana quiero todo resuelto, tenés autorización para trabajar y usar todo lo que necesites"
- L2 T1: H1 CONFIRMADO. Con la caché anterior fallan 5/5 casos (alta, edición OCR, borrado —un chunk borrado seguía llegando por la pierna vectorial—, cambio de colección —fuga de recorte—, revisión). Decisión IMP-01: invalidación global por revisión del universo cargado (FTS5 lee la base viva: una instantánea de contenido no podría fijar la pierna léxica). Cada evento `query` registra `corpus_revision`; el informe lista `retrieval_calls.corpus_revisions`.
- L3 T2: H2 CONFIRMADO. Páginas con texto pero sin chunks eran invisibles. Parámetro `paginas_sin_chunks` (false por defecto), evidencia con `retrieval_unit`. El escritorio hace el viaje bool ida y vuelta; mostrar el campo queda pendiente de revisión visual.
- L4 T3: el reranker devolvía el orden RRF sin avisar. `RerankOutcome`, degradación `rerank_fallback`, la línea base excluye los fallbacks del promedio y mide `no_answer_retrieval`.
- L5 T4: H3 confirmado en el espacio de embeddings; el resto de divergencias se documenta en `odd/reports/informe-integral-rag-2026-12.md`.
- L6 T4b: el verificador recibe la fecha del documento; regla 5 del prompt (cambio en el tiempo ≠ contradicción). Efecto real pendiente de corrida con modelo.
- L7 Informe final: `odd/reports/informe-integral-rag-2026-12.md`.

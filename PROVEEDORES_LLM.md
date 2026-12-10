# Proveedores LLM en coexistencia: OpenRouter y servidor OpenAI-compatible

**English:** [PROVEEDORES_LLM.en.md](./PROVEEDORES_LLM.en.md)

> Diseño de ENT-004 para EntropIA Pro y Lite. OpenRouter y el servidor OpenAI-compatible pueden estar activos a la vez. Cada tarea elige un proveedor y un modelo, sin que la URL del servidor propio cambie las demás tareas.

## 1. Diseño aplicado (alternativa A: proveedor por flujo)

Cada flujo generativo declara su proveedor en `<flujo>_provider` (`openrouter` | `custom` | `local`) y toma el modelo del slot propio de ese proveedor. La identidad en memoria es el par `{ proveedor, modelId }`, nunca una cadena concatenada. Un único resolvedor Rust (`resolve_flow_route` en `src-tauri/src/llm/route.rs`) reemplaza todas las comprobaciones de presencia de URL; el frontend (`routeFor` en `src/lib/model-fields.ts`) lo refleja con la misma regla: un pin explícito gana siempre; sin pin se aplica la ruta heredada (ver §4).

Los diez flujos enrutados (`Flow::ALL` / `FLOW_IDS`) son:

| Flujo | Clave de proveedor | Slot OpenRouter | Slot servidor propio | ¿Iba al servidor propio antes? |
|---|---|---|---|---|
| `general` | `general_provider` | `openrouter_model` | `openrouter_model_custom_server` (además, fallback compartido) | Sí |
| `ocrCorrection` | `ocrCorrection_provider` | `llm_ocr_correction_model` → hereda `openrouter_model` | `llm_ocr_correction_model_custom_server` | Sí |
| `summary` | `summary_provider` | `llm_summary_model` → hereda `openrouter_model` | `llm_summary_model_custom_server` | Sí |
| `ner` | `ner_provider` | `openrouter_ner_model` → hereda `openrouter_model` | `openrouter_ner_model_custom_server` | Sí |
| `triplets` | `triplets_provider` | `llm_triplets_model` → hereda `openrouter_model` | `llm_triplets_model_custom_server` | Sí |
| `schema` | `schema_provider` | Columna propia del esquema → `openrouter_model` | `extraction_schema_model_custom_server:<id>` | Sí |
| `rag` | `rag_provider` | `rag_model` → hereda `openrouter_model` | `rag_model_custom_server` (nuevo) | No, antes siempre OpenRouter |
| `help` | `help_provider` | `help_model` → hereda `openrouter_model` | `help_model_custom_server` (nuevo) | No, antes siempre OpenRouter |
| `research` | `research_provider` | Cadena compartida con RAG (`rag_model`) | `rag_model_custom_server` (compartido con RAG) | No, antes siempre OpenRouter |
| `writingAgent` | `writingAgent_provider` | `llm_writing_agent_model` (sin herencia general) | `llm_writing_agent_model_custom_server` (nuevo) | No, antes siempre OpenRouter |

El selector de modelo muestra los catálogos de los proveedores **habilitados** con insignia de procedencia (OpenRouter / Servidor propio / Local) y al elegir escribe a la vez la clave `<flujo>_provider` y el slot correspondiente. Los slots nunca se mezclan: un flujo `custom` sin modelo en su slot (ni en el fallback compartido) falla en vez de tomar el modelo de OpenRouter, y viceversa.

## 2. Alternativas descartadas

| | A. Proveedor por flujo (aplicada) | B. Registro de proveedores | C. Id prefijado `proveedor:modelo` |
|---|---|---|---|
| Forma | Dos interruptores más `<flujo>_provider`; los modelos siguen en los dos slots actuales | Un JSON con conexiones `{id, kind, base_url, secret_ref, enabled}` y registros por flujo | Codificar el proveedor dentro del texto del modelo |
| Migración | Pequeña: deriva pines e interruptores del estado actual | Grande: reconstruye cada slot en registros | Reescribe ids del usuario |
| Versiones anteriores | Siguen enrutando por presencia de URL (divergencia conocida, §5) | No ven los registros nuevos; misma divergencia | **Roto**: enviarían `custom:qwen…` como id de modelo |
| Extensibilidad | Un tercer proveedor remoto = nuevo valor del enum más su slot | N conexiones del mismo tipo | Parseo frágil: los ids OpenRouter ya contienen `/` y `:` |

Se aplicó **A** por ser el cambio mínimo que hace explícito el par `(proveedor, modelo)` ya existente, mantiene operativas las versiones anteriores con sus claves y deja B como paso natural si alguna vez se piden N conexiones. C se rechazó por romper las versiones anteriores y por el parseo frágil.

## 3. Interruptores independientes y comportamiento deshabilitado

Dos interruptores maestros, uno por proveedor; la URL deja de ser el interruptor:

| Clave | Efecto de desactivar |
|---|---|
| `openrouter_enabled` (`"1"` activo, `"0"` apagado) | Los flujos con pin `openrouter` fallan con `provider_disabled`; la clave y todos los modelos se conservan |
| `openai_compatible_enabled` | Los flujos con pin `custom` fallan con `provider_disabled`; la URL y todos los modelos se conservan |

Reglas:

- Ausente o en blanco significa **activo** (comportamiento heredado). Solo una palabra explícita de apagado desactiva: `0`, `false`, `no`, `off` (misma regla en el backend `is_provider_enabled` y en la interfaz).
- Desactivar **nunca borra** la clave, la URL ni los modelos; reactivar recupera el estado sin reconfigurar.
- Un flujo remoto sin proveedor utilizable falla con un error tipado y ruidoso; **no hay reintento silencioso de un proveedor a otro**:

| Código | Significado |
|---|---|
| `provider_disabled` | El flujo apunta a un proveedor apagado en su interruptor |
| `provider_unavailable` | Pin `custom` sin URL utilizable, o pin `local` sin motor local (Lite) |
| `no_model_for_provider` | Proveedor activo pero sin modelo en el slot del flujo (ni fallback compartido) |
| `invalid_custom_server` | La URL del servidor propio está configurada pero es inutilizable (mismo texto que el código previo) |
| `openrouter_key_missing` | La ruta OpenRouter necesita la clave y no hay ninguna guardada (mensaje heredado en español) |

## 4. Migración

Dos migraciones puntuales de configuración, idempotentes y solo de escritura en claves ausentes; las claves heredadas jamás se modifican ni se borran:

- `custom_server_models_migrated`: copia cada slot heredado no vacío a su slot `*_custom_server` ausente (solo si hay URL configurada; sin URL no hace nada y deja el marcador sin fijar para una URL futura). Los modelos por esquema se copian desde la tabla `extraction_schemas`.
- `provider_coexistence_migrated`: fija `openai_compatible_enabled = "1"` si hay URL, `openrouter_enabled = "1"` si hay clave OpenRouter utilizable (fila cruda más interruptor `<key>_disabled`, sin E/S del llavero), y cada `<flujo>_provider`: `custom` si hay URL y el flujo era custom-capaz (los seis de la tabla), `openrouter` en caso contrario. Tras migrar, cada flujo enruta exactamente como antes.

La migración solo escribe `"1"` y pines, nunca `"0"`: un proveedor ausente se lee como activo, igual que el código heredado, así que la resolución es idéntica antes y después — incluido el error de clave ausente sobre el que la cola de lotes se aparca (`configuration_required`). Apagar un proveedor es siempre una acción explícita posterior del usuario. Sin pin (bases aún no migradas), el resolvedor aplica la ruta heredada: URL configurada → los seis flujos custom-capaces van a `custom`, el resto a `openrouter`.

## 5. Límites con versiones anteriores

La nueva versión conserva `openai_compatible_base_url` y ambos slots tal cual, así que una versión anterior sigue funcionando con el último estado del usuario. Divergencia conocida mientras la URL esté configurada: una versión anterior ignora los pines y los interruptores nuevos y envía al servidor propio **todos** los flujos custom-capaces, aunque la versión nueva los haya repartido entre proveedores o haya apagado el servidor propio. Es el costo documentado de no reescribir claves heredadas (decisión de la alternativa A).

## 6. Credenciales y destinos separados

- La configuración vive en la tabla local `app_settings` del dispositivo (**no sincronizada**); las claves API viven en el llavero del SO tras `secret_ref:` y la lectura resuelve el secreto sin registrarlo. El interruptor `<key>_disabled` hace que una clave guardada se lea como ausente.
- La ruta del servidor propio no usa la clave de OpenRouter. Los clientes de escritorio y Ayuda omiten la autorización; los clientes compartidos de Investigación y Escritura pasan una credencial vacía, que puede producir una cabecera `Bearer` vacía. No se verificó en vivo la compatibilidad de esa cabecera.
- Cada proveedor conserva su endpoint, prueba de conexión, catálogo y estado de error. El servidor propio no reintenta vía OpenRouter ni Vercel. La ruta OpenRouter conserva la integración existente con Vercel; el cambio no extiende ese fallback al servidor propio.
- Los catálogos también van por fuente: la lista OpenRouter es pública y cacheada en el servidor; la del servidor propio es siempre en vivo con timeout corto; un servidor inalcanzable se informa como `catalog_unreachable:…`.

## 7. Identidad proveedor × modelo

La identidad es siempre el par `{ proveedor, modelId }`: el proveedor sale de `<flujo>_provider` y el modelo sale **solo** del slot de ese proveedor (slot propio, luego fallback compartido `openrouter_model_custom_server` en el lado propio; slot propio, luego `openrouter_model` general en el lado OpenRouter, con las excepciones de la tabla del §1). El selector fusionado escribe ambas claves juntas para que nunca queden desincronizadas. `research` comparte la cadena RAG en ambos lados; `schema` usa su columna propia en OpenRouter y su clave por id en el lado propio.

## 8. Motor local (Pro) y modo `auto`

- `local` es un tercer valor de proveedor, ofrecido solo con el motor `local-ml` compilado (Pro). En Lite un pin `local` resuelve al error ruidoso `provider_unavailable` en el backend en vez de facturar silenciosamente otro proveedor.
- `llm_mode` (`local` | `openrouter` | `auto`) decide entre motor local y ruta remota; el resolvedor solo decide **qué** proveedor remoto (o respeta un pin `local` explícito, que gana incluso si `llm_mode` pedía remoto). En Pro el valor por omisión es `local` (siempre Gemma local, sin red); un valor desconocido avisa en el registro y usa el motor local.
- Comportamiento remoto sin proveedor utilizable (decisión D3): `openrouter` falla con error explícito; `auto` cae al Gemma local e informa qué motor respondió (`engine_used`). En Lite no hay motor local: el chat RAG siempre resuelve la ruta `rag` y cualquier fallo es un error explícito.
- Matiz verificado de NER en lote (corrección `1bc62e43`): en Pro con `llm_mode=local`, NER corre en el motor local por `ner_fallback_config` aunque su pin diga `openrouter`, así que la interfaz no debe exigir clave OpenRouter en ese caso. La verificación cubrió solo NER; corrección, tripletas, resúmenes y `auto` conservan la regla pin-gana.

## 9. Embeddings fuera del alcance (decisión D1)

Los embeddings **no** pasan por el servidor propio: siguen en OpenRouter o en local según `embedding_provider`, con modelo `openrouter_embedding_model` (canónico `baai/bge-m3`, vectores de 1024 dimensiones, contrato `bge-m3-6000-char-weighted-mean-l2-v1`) o directorio local `local_embedding_model_dir`. RAG, Ayuda, Investigar y el agente de Escritura sí se abrieron al servidor propio; los embeddings quedaron excluidos a propósito (necesitarían `/v1/embeddings` más una regla de compatibilidad de índice que nadie pidió).

## 10. Límites de verificación

- Alcance de la verificación: resolución por proveedor, migración, selección de modelos y comportamiento de Pro/Lite mediante pruebas automatizadas.
- El candidato integrado pasó 5.112 pruebas de escritorio en Pro y 5.005 en Lite, además de las pruebas de Rust y Clippy. No se probaron proveedores reales ni se hizo una comprobación gráfica de la interfaz.
- Actualizá estas tablas cuando cambien las claves, los errores o los flujos. La edición inglesa mantiene la misma estructura.

## 11. Referencias

- Backend: `src-tauri/src/llm/route.rs` (resolvedor y errores), `src-tauri/src/db/repairs.rs` (migraciones `provider_coexistence_migrated`, `custom_server_models_migrated`), `src-tauri/src/llm/openrouter.rs` (sin autenticación ni fallback Vercel en destino propio), `src-tauri/src/rag/commands.rs` (`resolve_answer_mode`, D3), `src-tauri/src/nlp/embeddings.rs` (alcance de embeddings).
- Frontend: `src/lib/model-fields.ts` (`routeFor`, slots por proveedor), `src/lib/settings.ts` (`SETTINGS_KEYS`), `ModelPicker.svelte`, `SettingsView.svelte`, pestañas de Ayuda/RAG/lotes.

# Aviso de privacidad de EntropIA Pro y Lite

**English:** [PRIVACY.en.md](./PRIVACY.en.md)

EntropIA es una aplicación de escritorio *local-first* disponible en dos variantes: **Pro** (IA local más proveedores remotos opcionales) y **Lite** (IA remota, salvo el reconocimiento de texto con OCRL). Las colecciones, los archivos importados, el texto extraído, las notas, los manuscritos, los índices, los resultados de IA y las copias de seguridad se almacenan en el equipo del usuario. El contenido solo sale del equipo cuando se configura o ejecuta un proveedor remoto, cuando se sincroniza una biblioteca de Zotero en la Biblioteca o cuando se activa la sincronización entre dispositivos.

En **Lite** el único motor local de reconocimiento de texto es OCRL, que lee las páginas en el equipo y no las envía a ningún proveedor. OCRH, transcripción, corrección, resúmenes, entidades, relaciones, embeddings, Chat, Investigar y el agente de Escritura envían el contenido necesario a los proveedores remotos configurados. En **Pro**, esas tareas pueden ejecutarse localmente en el equipo y cualquier envío externo depende de los modos seleccionados en Configuración.

Algunos accesos de red se producen **de manera automática**, sin una solicitud explícita en ese instante: la carga de teselas al abrir el mapa, la geocodificación al guardar una entidad de tipo lugar, el título automático de una conversación nueva de chat, el procesamiento en segundo plano de una biblioteca de Zotero ya sincronizada, la comprobación de actualizaciones de Microsoft Store (Lite en Windows) y, en Pro, la descarga del runtime de IA al iniciar por primera vez. Todos se detallan a continuación.

## Qué permanece local por defecto

| Dato | Manejo por defecto |
| --- | --- |
| Colecciones y metadatos | Se almacenan en el directorio local de datos de EntropIA. |
| Archivos (assets) importados | Se copian al directorio local de datos durante la importación. |
| OCR, texto extraído e historial de transcripciones (`transcription_versions`) | Se guardan localmente en la base de datos; el historial de versiones de transcripción no viaja con la sincronización en la nube. |
| Índices FTS, embeddings, entidades y resúmenes | Se almacenan localmente al generarse. |
| Manuscritos de Escritura y su historial de versiones | Se guardan localmente en la base de datos de la aplicación. |
| Biblioteca (catálogo de Zotero, archivos PDF locales y anotaciones `zotero_annotation_*`) | El catálogo, los PDF locales y las anotaciones (`zotero_annotation_*`) permanecen locales (las anotaciones solo se sincronizan con la Web API de Zotero si se configura esa clave). No viajan en el canal ordinario de sincronización en la nube; únicamente pueden sincronizarse resultados derivados (embeddings y páginas OCR en Markdown) si la sincronización está activa y el servidor anuncia `bibliography-derived-v1` (ver abajo). |
| Copias de seguridad | Se escriben únicamente en la carpeta seleccionada por el usuario. |
| Historial de procesos de cada documento | Se guarda localmente; no viaja con la sincronización en la nube. |
| Conversaciones del chat de ayuda y su índice del manual | Se guardan localmente (historial en la carpeta de datos, índice en la caché); no viajan con la sincronización en la nube. |
| Credenciales de asistentes externos | Se guardan en el gestor de credenciales del sistema o en un archivo legible solo por el usuario del sistema, junto con un registro local de auditoría. |
| Modelos locales (Pro y Lite) y dependencias de runtime (Pro) | Se almacenan localmente en los directorios de datos y caché de la aplicación. |
| Claves de API y token de sesión de sincronización | Se guardan en el gestor de credenciales del sistema operativo, nunca en la base de datos de la aplicación ni en las copias de seguridad. |

## Actividad de red

| Función | Destino | Qué puede enviarse o descargarse |
| --- | --- | --- |
| Runtime de IA (Pro) | Releases firmados del repositorio de EntropIA en GitHub | Al iniciar por primera vez, descarga el `runtime-pack` firmado con Ed25519 verificando firma y SHA-256; luego instala las dependencias desde su wheelhouse offline. |
| Paquete de OCRL (Pro y Lite) | GitHub (`raw.githubusercontent.com/zibo-chen/rust-paddle-ocr`) y GitHub Releases (`HumaLab/EntropIA-Pro-Lite`, `models-ocrl-v1`) | Solo cuando el usuario acepta la descarga, una sola vez (67 MiB): PP-OCRv6 Tiny y PP-DocLayoutV4. En Pro solo hace falta si se elige ese motor: el predeterminado viene con la base de IA de Pro. No envía contenido; después OCRL funciona sin conexión. |
| Modelos locales y binarios GPU de Pro | Hugging Face y GitHub Releases (`ggml-org/llama.cpp`, tag `b11429`) | Solo cuando el usuario solicita la descarga (o la aprueba a un asistente mediante `models_setup`): desde **Hugging Face** se descargan Gemma 4, BGE-M3, `bge-reranker-v2-m3`, GLM-OCR GGUF, PaddleOCR-VL 1.6 GGUF, Qwen3-VL, Parakeet TDT + Sortformer y `faster-whisper`; desde **GitHub Releases** (`ggml-org/llama.cpp`, `b11429`) se descargan los binarios GPU de `llama-server` (CUDA/Vulkan en Windows, ROCm/HIP o Vulkan en Linux, Metal en macOS arm64). Una vez descargados, se ejecutan sin conexión. |
| Bootstrap de dependencias (Pro) | Fuentes configuradas de runtime y paquetes | Descarga archivos de runtime, paquetes Python o herramientas cuando aún no están presentes localmente. |
| LLM y embeddings con OpenRouter | API de OpenRouter | Envía el texto necesario para la tarea solicitada (corrección, resumen, entidades, relaciones, esquemas propios, Chat, Investigar, agente de Escritura, embeddings y reordenamiento de pasajes) junto con la clave de API configurada. |
| Respaldo Vercel AI Gateway | API de Vercel AI Gateway (`ai-gateway.vercel.sh`) | Solo si se guardó una clave de Vercel y OpenRouter falla en un flujo de `OpenRouterClient`: reenvía ese mismo pedido de texto (corrección OCR, resúmenes, entidades, triples, esquemas propios o Chat RAG) con el mismo modelo. No se aplica a Investigar (agente de investigación), al agente de Escritura ni al Chat de ayuda. |
| Servidor compatible con OpenAI (opcional) | La dirección configurada en la tarjeta de OpenRouter | Si se configura, las tareas de generación compatibles (corrección, resúmenes, relaciones, esquemas, Chat) se envían a ese servidor en lugar de OpenRouter, sin cabecera de clave ni respaldo de Vercel. Un servidor local no saca datos del equipo. |
| Transcripción con AssemblyAI | API de AssemblyAI | Sube el archivo de audio seleccionado para transcripción o dictado usando la clave de API configurada. |
| OCRH con GLM-OCR remoto | API de GLM-OCR (`z.ai`) | Sube las imágenes o páginas PDF seleccionadas para OCR de alta calidad usando la clave de API configurada. |
| Título automático de conversación | API de OpenRouter | Al responderse la primera pregunta de una conversación nueva de chat, envía esa pregunta y esa respuesta (recortadas a 600 caracteres cada una) para proponer un título. Ocurre automáticamente sin acción explícita del usuario. |
| Zotero local | API local de Zotero en el mismo equipo (`127.0.0.1:23119`) | Lee referencias, adjuntos y bibliotecas para citas y para la Biblioteca. El tráfico no sale del equipo. |
| Biblioteca (procesamiento de obras de Zotero) | GLM-OCR y OpenRouter | Tras solicitar la sincronización de una biblioteca de Zotero, procesa sus obras en segundo plano: en Lite con OCRH, el valor inicial, envía a GLM-OCR las páginas escaneadas o con texto ilegible de los PDF; en Lite con OCRL y en Pro, esas páginas se leen en el equipo. Envía a OpenRouter el texto de las obras y pasajes para calcular embeddings (en Pro, según el modo de embeddings configurado). Continúa al reabrir la aplicación hasta finalizar. |
| Búsqueda por significado en la Biblioteca | API de OpenRouter | Envía la consulta (o el texto seleccionado con «Buscar desde la selección») para calcular su embedding. |
| Consultas bibliográficas de Investigar | Zotero local y OpenAlex (`api.openalex.org`) | Cuando se aprueba un plan con consultas bibliográficas, envía dichas consultas para obtener metadatos de obras. |
| Importación desde Internet Archive | `archive.org` y sus subdominios | Envía las búsquedas, identificadores o enlaces indicados y descarga los archivos elegidos. El servicio recibe la dirección IP y las consultas. |
| Geocodificación de lugares | Nominatim de OpenStreetMap (`nominatim.openstreetmap.org`) | Al crear o editar una entidad de tipo lugar, envía el texto del lugar para resolver sus coordenadas. Ocurre aunque nunca se abra el mapa; el servicio recibe la dirección IP y el texto consultado. |
| Mapa de ubicaciones | Servidores de teselas de OpenStreetMap (`tile.openstreetmap.org`) | Al abrir el mapa, solicita las teselas visibles; el servicio recibe la dirección IP, metadatos de la solicitud y las coordenadas/zoom codificados en las URL. |
| Sincronización entre dispositivos | Servicio de sincronización de EntropIA, operado por HLab (`entropia-cloud.app.hlab.com.ar`) | Envía credenciales al registrar la cuenta o iniciar sesión y transfiere las filas y archivos sincronizados (ver sección siguiente) sobre HTTPS/TLS con token bearer del dispositivo. |
| Compartir un manuscrito | El mismo servicio de sincronización (`entropia-cloud.app.hlab.com.ar`) | Envía el manuscrito compartido junto con sus imágenes a la cuenta destinataria indicada. |
| Enviar a `hlab.com.ar` | `hlab.com.ar` | Solo cuando el usuario lo solicita explícitamente: envía el título (`title`) y el HTML renderizado (`html`) del manuscrito junto con la clave de publicación guardada. |
| Clave de la Web API de Zotero | `api.zotero.org` | Solo si se configura una clave: verifica la clave y muestra sus permisos; lee y escribe anotaciones de PDF de la biblioteca personal (resaltados y comentarios) y, desde el Navegador, completa campos vacíos de un elemento al usar **Copiar a Zotero**. |
| Navegador integrado | Los sitios web visitados | Carga las páginas abiertas y los PDF descargados como cualquier navegador; el perfil normal guarda cookies y datos de sitios en el equipo, separados de la aplicación. El modo incógnito no conserva sesiones. Podés solicitar el borrado en Configuración para el próximo reinicio. |
| Chat de ayuda | API de OpenRouter; GitHub y `hlab.com.ar` | Envía las preguntas que no se resuelven con las respuestas locales del manual junto con los fragmentos consultados del manual. Solo si el usuario marca explícitamente cada casilla se incluyen el diagnóstico saneado (versión, modos, estado sí/no de claves, últimos errores sin rutas ni textos entre comillas) o fragmentos de documentos del usuario. Para consultas fuera del manual puede leer el repositorio público en GitHub y la página de EntropIA en `hlab.com.ar`. En Pro con **Modo LLM** en **Local**, responde Gemma en el equipo sin enviar datos externos, salvo en la consulta donde se marque **Usar OpenRouter**. El historial queda solo en el equipo. |
| Asistentes externos (MCP) | El asistente conectado y su proveedor de IA | Desactivado por defecto. EntropIA escucha únicamente en el equipo local (`127.0.0.1` y, en Windows, una tubería con nombre restringida al usuario). Todo lo que el asistente lee pasa a su conversación y a su proveedor (Anthropic, OpenAI u otro). Las acciones que generan gasto, importan, reemplazan texto o eliminan datos requieren aprobación explícita en la aplicación. |
| Lista de modelos de OpenRouter | API de OpenRouter | Al probar la conexión o abrir un selector de modelo, consulta el catálogo de modelos usando la clave configurada. |
| Aviso de actualización (Lite en Windows) | Microsoft Store | Consulta si existe una versión más reciente publicada en la tienda. No descarga ni instala actualizaciones por sí mismo. |
| Enlaces externos en la interfaz | Navegador o controlador del sistema operativo | Abre la URL seleccionada fuera de la aplicación. |

El código base actual no incluye ningún servicio independiente de analítica o telemetría. Los registros operativos (*logs*) se escriben localmente para diagnóstico.

## Sincronización entre dispositivos

La sincronización está **desactivada hasta que se inicia sesión**. Al activarla:

- El destino es el servicio de sincronización de EntropIA, operado por HLab (`entropia-cloud.app.hlab.com.ar`); la aplicación no permite cambiar esa dirección.
- El transporte exige **HTTPS/TLS** con autenticación mediante **token bearer del dispositivo** (no emplea cifrado de extremo a extremo del lado del cliente).
- El token de sesión se almacena en el gestor de credenciales del sistema operativo (llavero en Linux, Administrador de credenciales en Windows, Llavero en macOS), nunca en la base de datos de la aplicación.
- En **¿Qué querés sincronizar?**, se elige qué envían todos los equipos de la cuenta: la elección se hace en uno, requiere conexión, se guarda en el servicio y los demás la adoptan en su próxima sincronización. Con **Solo escritos**, la opción predeterminada, el servicio recibe únicamente los manuscritos de Escritura, con sus imágenes y sus citas; las fotos y las colecciones no se envían ni quedan respaldadas en la nube. Pasar a **Todo** pide confirmación y hace que cada equipo suba también lo que había quedado sin enviar. Volver a **Solo escritos** no borra lo que ya está en el servidor: para quitarlo está **Liberar espacio en la nube**, que elimina del servicio las colecciones, las fotos y los archivos, conserva los escritos y no toca los datos locales. Si después se elige **Todo**, los equipos vuelven a subir todo.
- Con **Todo**, el servicio recibe colecciones, documentos y sus archivos, textos, notas, tópicos, anotaciones del corpus, entidades, relaciones, resultados de IA, embeddings, conversaciones del Chat, manuscritos con sus imágenes, investigaciones terminadas o fallidas, contexto de proyecto para la IA por colección, alias de entidades y la oración de origen de cada relación, con la misma sensibilidad que tengan las colecciones del usuario.
- **Resultados derivados de Biblioteca (`bibliography-derived-v1`):** aunque el catálogo de Zotero, las anotaciones de PDF (`zotero_annotation_*`) y los archivos PDF locales permanecen exclusivamente locales, con la opción **Todo** y cuando el servidor anuncia la capacidad `bibliography-derived-v1`, la aplicación puede sincronizar resultados derivados de Biblioteca —embeddings (`sync_derived_vectors`) y páginas OCR en Markdown (`sync_derived_ocr_pages` junto con `sync_derived_contracts`)— para que un segundo dispositivo de la misma cuenta no deba recalcular ni volver a pagar ese procesamiento.
- **Datos que no se envían en la sincronización en la nube:** catálogo y PDF locales de la Biblioteca, anotaciones de Biblioteca (`zotero_annotation_*`), historial de versiones de transcripción (`transcription_versions`), esquemas propios, historial de procesos, conversaciones del chat de ayuda, asistentes externos emparejados, preferencias locales, colecciones de ejemplo y claves de API.

Para interrumpir el envío remoto por completo, cerrar la sesión de sincronización; los cambios sin sincronizar, y los que se hagan sin sesión, se envían si se vuelve a entrar con la misma cuenta. La opción **Borrar mis datos del servidor**, en Configuración → Sincronización, elimina los datos remotos de la cuenta conservando intactos los datos locales.

## Claves de API

Las claves de OpenRouter, Vercel AI Gateway, AssemblyAI, GLM-OCR, Zotero y la clave de publicación de `hlab.com.ar` son credenciales provistas por el usuario y deben tratarse como secretos:

- No incluir archivos de datos ni configuraciones locales en repositorios de código.
- Revisar los logs antes de compartirlos para evitar exponer nombres de proveedores, errores de solicitud o detalles de configuración.
- Rotar cualquier clave si se sospecha que fue expuesta.

## Control del usuario

- **Modos locales (Pro):** seleccionar ejecución local en Configuración para evitar el envío de contenido a proveedores remotos. En Lite, toda tarea de IA salvo OCRL utiliza proveedores remotos; evitar ejecutarla sobre material que no deba enviarse.
- **Selector «Usar esta API» por proveedor:** permite desactivar un proveedor remoto de forma temporal o permanente sin eliminar la clave guardada en el gestor de credenciales.
- **Eliminación de claves:** usar **Quitar clave** en Configuración para deshabilitar definitivamente un proveedor remoto. Sin clave de OpenRouter tampoco se genera el título automático de conversaciones ni se procesa la Biblioteca por significado; sin clave de Vercel no opera el respaldo.
- **Biblioteca (Zotero):** no sincronizar bibliotecas de Zotero en la Biblioteca si no se desea enviar su texto a OpenRouter. En Lite, elegir **OCRL** en **OCR de la Biblioteca** evita enviar páginas escaneadas a GLM-OCR.
- **Geocodificación:** no marcar entidades como lugar si no se desea consultar su texto en Nominatim.
- **Asistentes externos y chat de ayuda:** mantener desactivado **Permitir asistentes externos** cuando no se utilicen, revocar asistentes en desuso y dejar desmarcadas las casillas **Diagnóstico** y **Mis documentos** en el chat de ayuda si no se desea enviar esa información a OpenRouter.
- **Sincronización:** cerrar la sesión de sincronización para detener toda transferencia con el servidor de HLab.
- **Copias de seguridad:** contienen la totalidad del archivo local; almacenarlas en una ubicación protegida.
- **Borrado local completo:** eliminar el directorio local de datos de la aplicación borra bases locales, logs, archivos de runtime y salidas generadas. Las claves de API y el token de sincronización se eliminan desde Configuración o cerrando sesión.

## Limitaciones

Este aviso describe el comportamiento de EntropIA Pro y Lite. Los proveedores y servicios externos (OpenRouter, Vercel, AssemblyAI, z.ai, OpenStreetMap, Internet Archive, OpenAlex, Zotero, Microsoft, GitHub y Hugging Face) se rigen por sus propias políticas de privacidad, plazos de retención y controles de cuenta.

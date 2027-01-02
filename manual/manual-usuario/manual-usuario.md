# EntropIA Pro y Lite

## Manual de usuario

**Versión de EntropIA:** 1.9.1 · **Actualizado:** noviembre de 2026 · **English:** [User manual](manual-usuario.en.md)

Para comprobar qué versión y qué variante tenés instalada, mirá la barra inferior: el nombre de la aplicación dice **EntropIA Pro** o **EntropIA Lite**.

**Dirigido a:** investigadores, docentes, estudiantes y personas que trabajan con documentos, imágenes, PDF, audio y archivos de investigación.

![Captura de EntropIA Lite: una colección de fuentes con sus documentos y el panel de análisis textual.](images/EntropIA-Coleccion.webp)

Este manual acompaña el recorrido completo: **preparar el espacio de trabajo → reunir fuentes → obtener y revisar texto → buscar y analizar → investigar → escribir con citas → exportar y respaldar**. No necesitás configurar todas las funciones para empezar.

**Un manual para las dos variantes.** EntropIA se distribuye como **Lite** (la IA por servicios de Internet, salvo el reconocimiento de texto con OCRL, que corre en tu equipo) y **Pro** (motores de IA que corren en tu equipo, más los mismos servicios remotos como opción). Las pantallas, los botones y los flujos son los mismos; cambia *quién hace* el reconocimiento de texto, la transcripción y las tareas de IA. Este manual describe la base común y marca las diferencias con recuadros **En Pro** o **En Lite**. El resumen completo está en [Lite y Pro: qué cambia](#lite-y-pro).

> **Cómo leer las imágenes.** Las capturas muestran EntropIA Lite con un corpus de ejemplo; tus títulos, recuentos y resultados serán diferentes, y en Pro algunas pantallas suman controles de los motores locales. Los recortes están identificados como «Detalle» y conservan la interfaz original. Los diagramas explican procesos, no representan pantallas. La mayoría de las capturas corresponden a la versión 1.3.0. Las del Chat, Investigar y su informe, el Navegador y el detalle de Zotero son de la 1.1.1, porque muestran respuestas de IA, páginas web o una biblioteca de Zotero que no se pueden reproducir con el corpus de ejemplo; esas pantallas no cambiaron de forma visible. Las novedades de la 1.4.0 a la 1.9.1 (la corrección de cajas del layout, el historial de procesos, las versiones de imágenes, los alias de entidades, la pestaña **Frases**, el chat de ayuda, las pestañas **Motores** y **Modelos locales** en Pro, entre otras) se describen sin captura. En la edición web, pulsá cualquier imagen para abrirla a tamaño completo en otra pestaña.

### Elegí tu recorrido

| Quiero… | Empezar por… |
|---|---|
| Usar EntropIA por primera vez | [Inicio rápido](#capitulo-1-inicio-rapido). |
| Preguntarle a la app cómo hacer algo o qué hacer cuando algo falla | [Chat de ayuda](#ayuda-en-la-app). |
| Saber si me conviene Lite o Pro, o qué cambia en la mía | [Lite y Pro: qué cambia](#lite-y-pro). |
| Configurar OCR, audio o asistencia de IA | [Proveedores y configuración](#capitulo-16-configuracion-y-herramientas-generales); en Pro, también [motores locales](#motores-locales-pro). |
| Ordenar un archivo y extraer texto | [Colecciones](#capitulo-4-crear-y-organizar-un-corpus) y [OCR / transcripción](#capitulo-6-obtener-texto-de-documentos). |
| Traer libros o documentos de Internet Archive | [Importar desde Internet Archive](#internet-archive). |
| Navegar la web y guardar páginas o PDF como fuentes | [Navegador](#navegador). |
| Encontrar evidencia y comparar fuentes | [Búsquedas](#capitulo-7-buscar-informacion), [análisis](#capitulo-8-analizar-documentos-y-colecciones) e [Investigación](#capitulo-10-investigacion). |
| Redactar con notas y bibliografía | [Escritura](#capitulo-11-escritura) y [Zotero y Biblioteca](#capitulo-12-zotero). |
| Buscar dentro de mi biblioteca de Zotero | [Biblioteca](#biblioteca). |
| Resaltar y comentar los PDF de Zotero | [Anotar los PDF de la Biblioteca](#anotaciones-zotero). |
| Recuperar un párrafo que el OCR cortó o no detectó | [Corregir una caja del layout](#corregir-cajas). |
| Ver qué procesos sufrió un documento, con qué herramienta y modelo | [Historial de procesos](#historial-de-procesos). |
| Dejar que Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor u otro asistente MCP consulte mi archivo | [Asistentes externos (MCP)](#asistentes-externos). |
| Unificar las distintas formas de escribir un mismo nombre | [Alias de entidades](#alias-de-entidades). |
| Ver con qué palabras aparece un término en una colección | [Frases y palabras asociadas](#frases). |
| Volver a otra versión de una imagen que edité | [Versiones de una imagen](#versiones-de-imagen). |
| Conservar o compartir resultados | [Exportar y descargar](#capitulo-17-exportar-y-descargar). |
| Guardar una copia de seguridad de todo | [Copias de seguridad](#copias-de-seguridad). |
| Resolver un problema | [¿Qué hago si…?](#capitulo-19-que-hago-si). |

## Índice

- [1. Inicio rápido](#capitulo-1-inicio-rapido)
- [2. Introducción a EntropIA Pro y Lite](#capitulo-2-introduccion-a-entropia-lite)
- [3. Conceptos básicos](#capitulo-3-conceptos-basicos)
- [4. Crear y organizar una colección de documentos](#capitulo-4-crear-y-organizar-un-corpus)
- [5. Trabajar con documentos, páginas y archivos](#capitulo-5-trabajar-con-documentos-y-assets)
- [6. Obtener texto de documentos](#capitulo-6-obtener-texto-de-documentos)
- [7. Buscar información](#capitulo-7-buscar-informacion)
- [8. Analizar documentos y colecciones](#capitulo-8-analizar-documentos-y-colecciones)
- [9. Notas y tópicos](#capitulo-9-notas-y-topicos)
- [10. Investigación](#capitulo-10-investigacion)
- [11. Escritura](#capitulo-11-escritura)
- [12. Zotero y Biblioteca](#capitulo-12-zotero)
- [13. Chat, ayuda y agentes de EntropIA](#capitulo-13-chat-y-agentes-de-entropia)
- [14. Procesamiento por lotes](#capitulo-14-procesamiento-por-lotes)
- [15. Sincronización y nube](#capitulo-15-sincronizacion-y-nube)
- [16. Configuración y herramientas generales](#capitulo-16-configuracion-y-herramientas-generales)
- [17. Exportar, descargar y respaldar](#capitulo-17-exportar-y-descargar)
- [18. Ejemplos paso a paso](#capitulo-18-ejemplos-paso-a-paso)
- [19. ¿Qué hago si…?](#capitulo-19-que-hago-si)
- [20. Consejos y buenas prácticas](#capitulo-20-consejos-y-buenas-practicas)
- [21. Glosario](#capitulo-21-glosario)
- [Anexo A. Algoritmos de búsqueda](#anexo-a-algoritmos-de-busqueda)

---

<a id="capitulo-1-inicio-rapido"></a>
## Capítulo 1. Inicio rápido

Si es la primera vez que utilizás EntropIA, empezá por acá. En este recorrido vas a crear una colección, importar un documento, obtener su texto y encontrar una palabra dentro del material. Si en algún paso te trabás, pulsá la burbuja de [ayuda](#ayuda-en-la-app) de la barra inferior y preguntale a la app.

### 1.1. Qué vamos a hacer

![Recorrido rápido: colección, importación, apertura, texto y búsqueda.](images/01-inicio-rapido-flujo.svg)

Elegí un PDF escaneado o una imagen **PNG o JPG** que puedas usar como ejemplo. Si contiene información privada, elegí otro archivo para probar: en Lite, al pedir el reconocimiento con **OCRH**, EntropIA envía la página o imagen al servicio GLM-OCR por Internet.

**Antes de empezar:**

- **En Lite**, para reconocer texto en imágenes o PDF con **OCRH** necesitás conexión a Internet y una clave de acceso de GLM-OCR. Si ya está configurada, seguí con el paso 1. Si no, abrí **Configuración → APIs remotas → GLM-OCR**, pegá la clave, pulsá **Probar conexión** y luego **Guardar cambios**. La clave se obtiene en la cuenta del proveedor; EntropIA no crea esa cuenta por vos. Si no tenés clave, usá **OCRL**: lee en tu equipo, gratis, después de descargar una sola vez su paquete (67 MiB).
- **En Pro**, la primera vez que abrís la aplicación se descarga sola su base de IA local (un aviso muestra el avance y permite pausar o reintentar) y después se instalan las dependencias. Cuando termina, podés reconocer texto en tu equipo con **OCRL**, que viene con la base de IA de Pro, o con **OCRH** según el modo elegido en **Configuración → Motores**. No hace falta ninguna clave para el recorrido de este capítulo.

Más detalles en [Configuración](#capitulo-16-configuracion-y-herramientas-generales) y, para Pro, en [Motores locales](#motores-locales-pro).

### 1.2. Conocer la pantalla principal

![Detalle de Inicio, recortado de la captura de vista dividida: Continuar, Estado del corpus, Acceso rápido y Actividad reciente.](images/EntropIA-Inicio-detalle.webp)

Al abrir EntropIA llegás a **Inicio → Espacio de trabajo**, no directamente a la lista de colecciones. Desde ahí podés:

- **Importar:** abrir **Importar fuentes**, elegir una colección de destino o crear una y seleccionar archivos. Desde el mismo diálogo, **Desde Internet Archive** trae PDF públicos de archive.org (ver [4.3](#internet-archive)).
- **Recuperar:** comenzar una conversación nueva en el Chat para consultar el corpus. No restaura archivos ni copias de seguridad.
- **Escribir:** crear un manuscrito o retomar el que sigue vacío y sin título.
- **Continuar → Retomar:** volver a trabajos recientes.
- **Estado del corpus:** consultar cuántas colecciones y documentos tenés y el avance de OCR, STT, texto y embeddings. Los porcentajes indican procesamiento, no exactitud ni cobertura completa de un tema. Si cambió la configuración de embeddings mientras quedaban tareas pendientes, se muestra el aviso **N embeddings en pausa: cambió la configuración** con el botón **Reanudar** para continuar con la configuración actual.
- **Acceso rápido:** entrar en **Colecciones**, **Chat**, **Investigación** o **Escritura**. **Biblioteca** se abre desde la barra superior.
- **Actividad reciente:** abrir documentos modificados recientemente. Si hay un lote activo, su indicador permite ir a **Ver lote**.

En un espacio vacío, **Empezá con EntropIA** ofrece **Importar**, **Crear colección** o **Probar con documentos de ejemplo**. Para orientarte en las demás pantallas, reconocé estas zonas:

1. **Barra superior:** pestañas de trabajo, **Abrir nueva pestaña**, búsqueda general y accesos a **Inicio**, **Colecciones**, **Biblioteca**, **Navegador**, **Chat de investigación**, **Agente de investigación**, **Laboratorio**, **Escritura**, **Vista dividida**, **Base de datos** y **Configuración**. Los botones con solo un ícono muestran su nombre al pasar el cursor. El tema, el idioma y el zoom de interfaz se ajustan en **Configuración → Apariencia**.
2. **Explorador:** colecciones y, dentro de ellas, documentos y páginas o archivos. En una sola pantalla queda a la izquierda. En vista dividida se abre encima del panel activo.
3. **Área de trabajo:** lo que muestra la pestaña activa. Puede ser Inicio, una colección, un documento u otra herramienta.
4. **Paneles:** herramientas que cambian según la vista. En un documento aparecen **Notas**, **Texto**, **Análisis**, **Mapa**, **Búsquedas**, **Layout** (estructura de la página) y **Metadatos** (datos descriptivos del archivo).
5. **Barra inferior:** versión y, cuando corresponde, estados de sincronización, lotes y notificaciones. En el centro están los enlaces a GitHub y HLab y, justo encima del logo de GitHub, la **burbuja de ayuda** con el logo de EntropIA, que abre el [chat de ayuda](#ayuda-en-la-app).

Al cerrar EntropIA puede aparecer **Optimizando el archivo…**: la aplicación recupera espacio en disco de su base de datos. No apagues el equipo; la ventana se cierra sola al terminar. Si en ese momento hay otra tarea usando la base, la optimización se deja para el próximo cierre.

### 1.3. Crear o seleccionar una colección

Una colección es el espacio donde vas a reunir fuentes de un mismo proyecto, tema o fondo documental.

![Captura de Colecciones: explorador a la izquierda, filtro por nombre, tarjetas y botón de nueva colección con carpeta y signo más.](images/EntropIA-Colecciones.webp)

1. En **Colecciones**, pulsá el botón **Nueva colección**. También podés usar el botón con forma de carpeta y signo más del explorador lateral.
2. Escribí un nombre en **Nombre de la colección**. Por ejemplo: `Prensa local, 1930–1940`.
3. Si querés, agregá una **Descripción (opcional)**. Podés dejarla vacía.
4. Pulsá **Crear colección**.
5. Comprobá que aparece la nueva tarjeta en la pantalla. Pulsá su nombre para abrirla.

Si ya existe una colección adecuada, abrila en lugar de crear otra.

**¿Querés probar antes de cargar tus fuentes?** La primera vez que abrís EntropIA ya trae tres colecciones de ejemplo con material real de Mar del Plata: actas manuscritas del Concejo Deliberante de 1891, fichas de casas y chalets del catálogo de patrimonio de la UNMDP y páginas del diario *La Capital* de 1965 sobre el conflicto del filet. Cada documento viene con su texto y el análisis ya hecho —nombres, lugares ubicados en el mapa, relaciones, notas y resumen—, así podés recorrer todas las vistas o correr un lote sin gastar nada. Los ejemplos quedan solo en esa computadora: no se sincronizan con tu cuenta. Cuando no los necesites, borralos como cualquier colección; no vuelven a aparecer solos. Si el espacio está vacío y querés cargarlos de nuevo, usá **Probar con documentos de ejemplo** en Inicio.

### 1.4. Importar el primer documento

1. Dentro de la colección, pulsá el botón **Importar documento**. También podés arrastrar archivos desde el administrador de archivos del sistema y soltarlos sobre la colección.
2. En el selector de archivos, elegí uno o varios PDF, imágenes o audios admitidos y confirmá.
3. Esperá a que termine la importación. La sección **Resumen de importación** muestra el avance y luego indica cuántos archivos se importaron, omitieron o fallaron.
4. Revisá la lista de documentos; el título inicial se basa en el nombre del archivo.
5. Seleccioná un documento de la lista para abrirlo.

Si importás un único archivo correctamente desde una colección, puede abrirse directamente. Con varios archivos o incidencias, revisá la colección y el resumen. No hace falta volver a importarlo para abrirlo.

La importación **no** ejecuta OCR ni transcribe audio automáticamente. La única excepción son los PDF que ya traen texto digital legible: ese texto se guarda al importar como **texto nativo**, sin consultar a ningún servicio. La lista completa de formatos aparece en [Crear y organizar una colección de documentos](#capitulo-4-crear-y-organizar-un-corpus).

**Alternativa desde Inicio:** pulsá **Importar**, elegí **Destino** o **+ Nueva colección**, completá el nombre si corresponde y pulsá **Elegir archivos**. Para traer PDF de archive.org, usá **Desde Internet Archive** ([4.3](#internet-archive)). Para traer una carpeta entera, subcarpetas incluidas, pulsá **Elegir carpeta** (o arrastrá la carpeta sobre una colección abierta): los archivos se importan en orden de ruta, cada subcarpeta queda como un grupo propio en la colección y cada documento guarda su **Ruta en la carpeta** (por ejemplo `Fondo/Caja 2/f2.jpg`) en los metadatos técnicos. Se omiten los archivos ocultos y los de sistema (`Thumbs.db`, `desktop.ini`); una carpeta con más de 10.000 archivos se rechaza entera. Si cancelás el selector de archivos o de carpeta, no se crea la colección nueva. Al finalizar sin incidencias, se abre la colección; si hubo duplicados, archivos omitidos o errores, revisá el resumen y pulsá **Ir a la colección**. Durante la importación, esperá a que termine antes de cerrar.

### 1.5. Abrir el documento

1. En la colección, seleccioná la tarjeta del documento.
2. Para recorrer sus páginas o archivos asociados, usá **Página anterior** y **Página siguiente** en el panel del visor o el explorador lateral.
3. En imágenes y PDF, usá los controles de zoom del visor para acercarte o alejarte. Si toda la interfaz se ve pequeña, ajustá **Configuración → Apariencia → Zoom**; es un ajuste diferente del zoom de la página.
4. En el panel derecho, seleccioná la pestaña **Texto** para trabajar con el texto asociado a la página abierta.

### 1.6. Obtener el texto

Si ya hay texto procesado —por ejemplo, el texto nativo de un PDF digital—, elegí **Texto extraído** para verlo. Si la página es un escaneo o una foto, todavía no tiene texto: hay que reconocerlo.

1. Con un PDF o una imagen **PNG/JPG** abierto, elegí **Texto** en el panel derecho.
2. Pulsá **OCRH** para reconocer las palabras visibles en la página y esperá a que termine. También está **OCRL**, un reconocimiento más rápido que corre en tu equipo, en Lite y en Pro, y funciona sin conexión: en Lite, la primera vez pregunta antes de descargar su paquete (67 MiB); en Pro viene con la base de IA de Pro. En Pro, si tu equipo no tiene una GPU que pueda correr GLM-OCR (NVIDIA, o AMD, Intel o Apple con 4 GB de memoria de video), usá **OCRL**: OCRH local corre en el procesador y tarda unos 15 minutos por página, mientras que OCRL tarda segundos.
3. **En Lite**, OCRH usa GLM-OCR por Internet y necesita una clave válida. **En Pro**, OCRH usa el motor local o GLM-OCR según el **Modo OCRH** de Configuración. En los dos casos, pulsar OCRH siempre pasa la página por el motor de OCR, aunque ya tuviera texto nativo, y lo reemplaza.
4. Cuando aparezca el resultado, comparalo con la página original.

> El reconocimiento de texto convierte las palabras visibles en texto digital que EntropIA puede buscar y analizar. La lectura automática puede equivocarse; la página original sigue siendo la referencia.

### 1.7. Revisar el resultado

- Confirmá que el texto corresponde a la página seleccionada.
- Revisá nombres propios, fechas, números y palabras partidas entre líneas.
- Para corregir a mano, abrí **Texto** a la derecha y desplegá **Texto extraído**. El cambio se guarda automáticamente.
- Si usaste **OCRC**, la corrección ya reemplazó el texto. Para volver al original, abrí **Texto extraído** sobre el visor y usá **Restaurar OCR original**. Antes de hacerlo, conservá aparte cualquier corrección manual que quieras mantener.

### 1.8. Hacer la primera búsqueda

1. Escribí una palabra que veas en el texto en la búsqueda de la barra superior.
2. Esperá a que aparezcan resultados y elegí el documento correcto. La búsqueda general puede encontrar materiales de distintas colecciones.
3. Para encontrar palabras que ya aparecen en el texto, elegí **Búsquedas → Buscar por texto similar (FTS)**. Esta opción compara palabras; no busca por significado.
4. Si el texto recién reconocido no aparece, abrí **Análisis** en ese documento y pulsá **INDEX** para prepararlo para la búsqueda. Volvé a buscar cuando termine.
5. Abrí el resultado y comprobalo en el texto o en la imagen original.

### 1.9. Primer flujo completado

**Creaste o elegiste una colección → importaste un documento → obtuviste texto → revisaste el resultado → encontraste una palabra.**

Ya conocés el recorrido básico. Para ampliar cada paso, seguí con [organizar tus colecciones](#capitulo-4-crear-y-organizar-un-corpus), [OCR y transcripción](#capitulo-6-obtener-texto-de-documentos) y [búsquedas](#capitulo-7-buscar-informacion).

### 1.10. Inicio rápido visual

**1. Colección → 2. Importar → 3. Abrir → 4. Texto/OCRH → 5. Revisar → 6. Buscar**

Si no hay resultados, comprobá que el texto esté guardado y usá **Análisis → INDEX** para prepararlo. Si OCRH falla, revisá la conexión y la clave en **Configuración → APIs remotas** (en Pro, también el **Modo OCRH** en **Configuración → Motores** y el estado de los modelos en **Modelos locales**). La [ayuda](#ayuda-en-la-app) puede leer el diagnóstico y decirte qué falta.

<a id="pestanas-y-vista-dividida"></a>

### 1.11. Trabajar con varias pantallas

![Captura de Vista dividida: Consulta DB a la izquierda e Inicio a la derecha, cada panel con su propia pestaña.](images/EntropIA-Dividida.webp)

Podés tener hasta **4 pestañas**. Cada una recuerda su propio recorrido: **← Volver** en una no cambia las demás.

1. Pulsá **Abrir nueva pestaña**, el signo más junto a las pestañas. La nueva se abre en **Inicio**.
2. Elegí una pestaña por su nombre para volver a esa pantalla. El nombre sigue lo que esté abierto: una colección, un documento o una herramienta.
3. Si hay más de una, pasá el cursor sobre la pestaña y pulsá **Cerrar pestaña**. La última no se puede cerrar.
4. Al llegar a 4, el signo más se desactiva y muestra **Límite de 4 pestañas alcanzado**.

**Vista dividida** muestra dos pestañas al mismo tiempo:

1. Pulsá **Vista dividida** en la barra superior.
2. Si todavía no hay 4 pestañas, EntropIA abre una de Inicio al lado de la actual. Si ya hay 4, empareja la activa con la vecina.
3. Arrastrá la división para cambiar el tamaño. Cada lado conserva al menos el 40 % del espacio y un ancho mínimo de 640 píxeles. Un doble clic la devuelve al medio. Con el teclado, usá las flechas.
4. Si la ventana queda demasiado angosta, se muestra solo la pestaña activa; los paneles no se apilan. Ampliá la ventana para ver ambos otra vez. Si todavía no activaste la división, el botón puede estar deshabilitado hasta que haya ancho suficiente.
5. Pulsá otra vez **Vista dividida** para volver a una sola pantalla. Las dos pestañas siguen abiertas.

En vista dividida, el explorador no ocupa una columna fija. Abrilo con **Abrir explorador de documentos**: aparece sobre el panel activo y no achica el otro. **Cerrar explorador (Esc)** o la tecla Esc lo oculta. Al cambiar de pestaña o salir de Colecciones, también se cierra.

Si la ventana se estrecha y solo queda visible la pestaña activa, el explorador recupera su comportamiento lateral de una sola pantalla.

**Escritura** puede estar abierta en una sola pestaña. Si la pedís desde otra, EntropIA te lleva a la que ya la tiene. Si una pestaña llega a Escritura mientras otra la está usando, verás **Escritura está abierta en otra pestaña** y el botón **Ir a esa pestaña**.

Si eliminás una colección, un documento o una página, desaparece de todas las pestañas que lo tenían abierto.

---

<a id="capitulo-2-introduccion-a-entropia-lite"></a>
## Capítulo 2. Introducción a EntropIA Pro y Lite

EntropIA es una aplicación de escritorio para reunir materiales, reconocer texto, buscar información, tomar notas, analizar fuentes y redactar a partir de tus documentos. Hay dos variantes, **Lite** y **Pro**, construidas con el mismo código: comparten pantallas, archivo y flujos de trabajo (ver [2.3](#lite-y-pro)).

Tus notas y archivos se guardan en este equipo. **En Lite**, para reconocer texto con OCRH, transcribir audio y usar las funciones de inteligencia artificial, EntropIA se conecta por Internet a otros servicios, que necesitan una clave de acceso válida. **En Pro**, esas mismas tareas pueden correr en tu equipo, sin conexión, con motores locales; los servicios remotos quedan como opción o respaldo.

Un flujo habitual es:

**Organizar fuentes → importar → obtener texto si hace falta → revisar → buscar o analizar → registrar notas → redactar → exportar.**

Las respuestas y resúmenes automáticos son ayudas para el trabajo. Comprobá siempre las citas, nombres, fechas y conclusiones en las fuentes originales. EntropIA no reemplaza la lectura crítica ni las reglas de citación de tu institución.

### 2.1. Qué necesitás para cada tarea

| Tarea | En Lite necesitás… | En Pro necesitás… |
|---|---|---|
| Crear colecciones, importar, consultar archivos locales, tomar notas y escribir | Nada más. | Nada más. |
| Buscar palabras, ver frases frecuentes y contar frecuencias sobre texto ya guardado | Nada más: primero hay que disponer del texto. | Igual que Lite. |
| Reconocer texto de imágenes o PDF | **OCRL** local, gratis y sin clave; u **OCRH**: Internet y una clave de GLM-OCR / z.ai. | **OCRL** u **OCRH** local, sin conexión; o GLM-OCR remoto si lo elegís en **Modo OCRH**. |
| Corregir una caja del layout y volver a reconocer su texto | **OCRL** local, sin conexión ni clave. | Igual que Lite. |
| Consultar y exportar el historial de procesos de un documento | Nada más: el historial queda en este equipo. | Igual que Lite. |
| Transcribir audios o dictar | Internet y AssemblyAI; permiso de micrófono para dictado. | Transcripción y dictado locales (Parakeet o Whisper), o AssemblyAI según **Modo STT**. |
| Corregir, resumir y extraer entidades y relaciones | Internet y OpenRouter (o un servidor compatible con OpenAI, ver [16.1](#capitulo-16-configuracion-y-herramientas-generales)); Vercel AI Gateway como respaldo opcional. | El modelo local (Gemma) o OpenRouter según **Modo LLM**; corrector local Qwen3-VL para OCRC; spaCy local para NER. |
| Generar embeddings y buscar materiales parecidos | Internet y OpenRouter (`baai/bge-m3`). | BGE-M3 local (ONNX) u OpenRouter, según **Embeddings BGE-M3**. |
| Usar el Chat de investigación | Internet y OpenRouter. | El modelo local u OpenRouter según **Modo LLM**; reordenamiento local de pasajes con el reranker BGE. |
| Usar Investigar y el agente de Escritura | Internet y OpenRouter. | Igual que Lite: estas dos herramientas usan siempre OpenRouter. |
| Usar el [chat de ayuda](#ayuda-en-la-app) | Las preguntas frecuentes, nada más; el resto, la clave de OpenRouter con crédito. | Con el **Modo LLM** en **Local**, Gemma responde en el equipo con el manual, sin clave; para que haga acciones o lea tus documentos, la clave de OpenRouter. En los otros modos, igual que Lite. |
| Importar desde Internet Archive | Internet; no hace falta cuenta ni clave. | Igual que Lite. |
| Sincronizar y buscar en tu biblioteca de Zotero (**Biblioteca**) | Zotero abierto con comunicación local; OpenRouter para buscar por significado y GLM-OCR para leer PDF escaneados, u OCRL local si lo elegís en Configuración. | Zotero abierto; OCRL local para leer PDF escaneados y el motor de embeddings que elegiste (local o remoto). |
| Citar desde Zotero | Zotero abierto en este equipo y comunicación local habilitada. | Igual que Lite. |
| Anotar los PDF de la Biblioteca y sincronizar las anotaciones con Zotero | Internet y una clave de la Web API de Zotero con permiso de escritura en tu biblioteca personal. | Igual que Lite. |
| Conectar un asistente externo (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor u otro asistente MCP) | El asistente instalado en este equipo, con su propio proveedor y su cuenta. Leer el archivo no gasta en los proveedores de EntropIA. | Igual que Lite. |
| Sincronizar entre equipos | Internet y una cuenta de sincronización. Es opcional. | Igual que Lite. |
| Hacer copias de seguridad | Una carpeta con espacio, idealmente en otro disco. | Igual que Lite. |

Las cuentas de proveedores y la cuenta de sincronización son independientes. El uso de servicios remotos puede tener costos o límites del proveedor; una clave no equivale a uso ilimitado. **Lite no instala los motores locales de IA de Pro**; Pro los descarga e instala la primera vez que se abre.

**Requisitos del sistema.**

- **Lite** se instala en Windows x64 (Microsoft Store, `.exe` o `.msi`), macOS (Apple Silicon e Intel, `.dmg` universal) y Linux x64 (Ubuntu 22.04 o posterior, `.deb`).
- **Pro** se instala en Windows x64 (Microsoft Store —paquete MSIX `CONICET.EntropIAPro`, con conector `entropia-pro-agent-connector.exe` y runtime local en `%USERPROFILE%\.entropia\runtime`—, `.exe` o `.msi`) y Linux x64 (Ubuntu 22.04 o posterior, `.deb`). Necesita varios GB libres para la base de IA (unos 2,2 GB) y los modelos que descargues; algunos motores opcionales —GLM-OCR local, PaddleOCR-VL 1.6 GGUF en GPU y el corrector Qwen3-VL— requieren o aprovechan una GPU (NVIDIA, AMD, Intel o Apple con al menos 4 GB de memoria de video para OCRH y 6 GB para la IA de texto y el corrector).
- **macOS:** el instalador pide **macOS 13.3 Ventura o posterior**. EntropIA se muestra con el motor de Safari que trae tu Mac, y el visor de PDF necesita el de Safari 16.4 (que llega con 13.3): en versiones anteriores los PDF no abren.
- **Linux:** las claves se guardan en el llavero del sistema (gnome-keyring o KWallet); en instalaciones mínimas, instalá `gnome-keyring` y creá un llavero predeterminado.
- **Windows:** los instaladores de GitHub no están firmados; SmartScreen muestra «Windows protegió tu PC» y se continúa con **Más información → Ejecutar de todos modos**. Las versiones de Microsoft Store (Lite y Pro) sí están firmadas. EntropIA usa **Microsoft Edge WebView2** para mostrar la interfaz; si no está instalado en el equipo, aparece un aviso indicando cómo instalarlo antes de abrir la aplicación.

Lite y Pro abren **el mismo archivo** de trabajo (la carpeta `com.entropia.shared`, ver [17.3](#copias-de-seguridad)): si instalás las dos en el mismo equipo, o pasás de una a otra, ves las mismas colecciones, documentos y manuscritos. Cerrá una antes de abrir la otra. También comparten los ajustes: si abrís Pro sobre un archivo que configuró Lite, **Inicio** muestra una vez **Este archivo usa servicios en la nube** y ofrece pasar a local el dictado y, si detecta una GPU compatible (al menos 4 GB de VRAM para OCRH y 6 GB para la IA de texto), el OCRH y la IA de texto. **Usar los motores locales** los cambia; **Seguir con la nube** los deja como están. Los embeddings no se ofrecen: cambiar de proveedor recalcula todo el archivo. Cualquier modo se puede cambiar después en **Configuración → Motores**.

### 2.2. Preparar una sesión de trabajo segura

1. Conservá una copia externa de las fuentes originales y configurá las [copias de seguridad](#copias-de-seguridad) automáticas.
2. Configurá solo el proveedor que necesitás y probá con un archivo no sensible.
3. Importá una muestra pequeña y comprobá su texto antes de procesar muchas páginas.
4. Antes de cerrar, esperá que terminen las tareas importantes y que Escritura indique **Guardado**.
5. Exportá los resultados que necesites conservar fuera de EntropIA. La exportación y la sincronización tienen alcances distintos; ver [capítulo 17](#capitulo-17-exportar-y-descargar).

<a id="lite-y-pro"></a>
### 2.3. Lite y Pro: qué cambia

Las dos variantes tienen las mismas pantallas, el mismo archivo y los mismos flujos: colecciones, visor, notas, búsquedas, análisis, Chat, Investigar, Escritura, Biblioteca, Navegador, lotes, sincronización, copias de seguridad, asistentes externos y chat de ayuda. Lo que cambia es **dónde corre la IA**:

| Tarea | **EntropIA Lite** | **EntropIA Pro** |
|---|---|---|
| OCR rápido (**OCRL**) | PP-DocLayoutV4 + PP-OCRv6 Tiny, en el equipo: encuentra los bloques de la página y lee el texto. Se descarga una sola vez (67 MiB), después de preguntarte. | PP-DocLayoutV3 + PP-OCRv5 Latin, en el equipo: viene con la base de IA de Pro, sin otra descarga. En **Motor de OCRL** también podés elegir el motor de Lite, más rápido, con la misma descarga. |
| OCR de alta precisión (**OCRH**) | GLM-OCR remoto (z.ai). | **Modo OCRH**: local (**GLM-OCR local** o **PaddleOCR-VL 1.6 GGUF** en GPU, o **PaddleOCR-VL** en CPU), GLM-OCR remoto o **Automático**. |
| Corrección de OCR (**OCRC**) | OpenRouter. | OpenRouter o el corrector local **Qwen3-VL**: en **Modo LLM** **Local** o **Automático**, se prefiere automáticamente cuando está instalado y hay GPU con ≥6 GB de VRAM (aunque tengas clave de OpenRouter). |
| Transcripción (**STT**) | AssemblyAI. | **Modo STT**: local (Parakeet TDT o Whisper, con detección de hablantes opcional), AssemblyAI o **Automático**. |
| Resúmenes, relaciones, esquemas y Chat | OpenRouter (o un servidor compatible con OpenAI), con Vercel como respaldo opcional. | **Modo LLM**: modelo local Gemma (llama.cpp), OpenRouter o **Automático**. |
| Investigar y agente de Escritura | OpenRouter. | OpenRouter (igual que Lite). |
| Entidades (**NER**) | OpenRouter. | spaCy local, u OpenRouter. |
| Embeddings | OpenRouter (`baai/bge-m3`). | BGE-M3 local (ONNX) u OpenRouter. |
| Reordenamiento de pasajes del Chat | `cohere/rerank-4-fast` vía OpenRouter. | Reranker BGE v2 M3 local. |
| Pestañas exclusivas en Configuración | No aparecen (13 pestañas). | **Motores** (inicial) y **Dependencias de IA** (15 pestañas en total). |
| Instalación | Instalador chico, sin modelos. Windows, macOS y Linux. | Instalador liviano; la base de IA (unos 2,2 GB) se descarga sola al iniciar. Windows (`.exe`, `.msi`, Microsoft Store) y Linux (`.deb`). |
| Privacidad | Cada tarea de IA, salvo OCRL, envía el contenido necesario al proveedor. | Con los modos locales, el contenido no sale del equipo. |

En las dos, la corrección de cajas del layout usa OCRL en el equipo, Investigar y el agente de Escritura usan OpenRouter, y el chat de ayuda usa OpenRouter para lo que no responde en el equipo (en Pro con el **Modo LLM** en **Local**, responde Gemma en el equipo).

**¿Cuál me conviene?** Lite si querés empezar rápido, en cualquier sistema, y no te molesta pagar el uso de los proveedores. Pro si trabajás con material sensible que no puede salir del equipo, procesás mucho volumen o no siempre tenés conexión; a cambio necesita más disco, una primera descarga larga y un equipo más potente.

**En los modos «Automático» de Pro**, EntropIA prioriza un motor y recurre al otro si el primero falla o no está instalado: en **Modo LLM** y **Modo STT**, primero el local; en **Modo OCRH**, primero GLM-OCR remoto y después el local. Elegí **Local** si no querés que el contenido salga nunca del equipo.

---

<a id="capitulo-3-conceptos-basicos"></a>
## Capítulo 3. Conceptos básicos

| Concepto | Qué significa en la práctica |
|---|---|
| **Colección** | Un espacio para agrupar materiales de un tema, proyecto o fondo. |
| **Documento** o **ítem** | La ficha que aparece en una colección para representar un archivo. En algunos avisos de la interfaz aparece la palabra «ítem». |
| **Asset** | En algunos controles aparece «asset»: se refiere a una página o archivo dentro de un documento. |
| **Corpus** | El conjunto de documentos y colecciones que reunís para trabajar. |
| **Texto extraído** | Texto digital obtenido de una página, una imagen o un audio. No se crea solo al importar. |
| **OCR** | Reconocimiento de las palabras visibles en una imagen o PDF escaneado. Con OCRL se hace en el equipo; con OCRH, en Lite se solicita por Internet y en Pro puede hacerse en el equipo. |
| **Transcripción** | Texto generado a partir de las palabras de un audio. En Lite se solicita por Internet; en Pro puede hacerse en el equipo. |
| **Metadatos** | Datos que describen un archivo, como su nombre, tipo y otros campos. |
| **Tópico** | Una etiqueta para clasificar un documento, por ejemplo `migración` o `vivienda`. |
| **Nota** | Una observación de investigación asociada a un documento o una página. |
| **Búsqueda de texto (FTS)** | Encuentra términos y puede incluir variantes de escritura próximas; no interpreta el significado ni busca sinónimos. |
| **Embeddings** | Una forma de representar el texto para que EntropIA compare páginas o archivos que tratan temas parecidos. Se usa con **EMBED** y **Páginas similares**. |
| **Recuperación** | Selección de pasajes de tus documentos que el Chat puede usar para preparar una respuesta. |
| **Pestaña** | Una pantalla de trabajo independiente. Podés tener hasta cuatro, y cada una conserva su recorrido. |
| **Vista dividida** | Dos pestañas visibles al mismo tiempo, separadas por una división que podés mover. |
| **Biblioteca** y **obra** | La Biblioteca reúne las referencias de Zotero que sincronizaste en EntropIA; cada referencia es una obra, con sus adjuntos y su texto. Es distinta de tus colecciones. |
| **Pasaje** | Fragmento del texto de una obra de la Biblioteca que una búsqueda o el Chat pueden mostrar y citar. |
| **Copia de seguridad** | Carpeta con la base de datos y todos los archivos de EntropIA, hecha a mano o en forma automática. |
| **Versión** | Estado anterior de un manuscrito que Escritura guarda para que puedas leerlo o restaurarlo. Las imágenes también tienen [versiones](#versiones-de-imagen): el archivo que deja cada edición. |
| **Texto nativo** | Texto digital que ya trae un PDF. Se guarda al importar, sin OCR; **OCRH** lo reemplaza si pedís reconocer la página. |
| **Contexto para la IA** | Descripción de una colección (tema, período, convenciones, grafías de nombres) que leen el Chat, Investigar, la corrección de OCR y el agente de Escritura. |
| **Alias** | Una forma alternativa de un nombre (`C. Cuevas`) unida a su nombre canónico (`Carmela Cuevas`) en todo el archivo. |
| **Variante** | **Lite** (IA por Internet, con OCRL en el equipo) o **Pro** (IA local más servicios remotos opcionales). |
| **Chat de ayuda** | Asistente que responde cómo usar EntropIA a partir de este manual; es distinto del Chat de investigación. |
| **MCP** | Protocolo con el que un asistente externo (Claude Code, Codex…) se conecta a EntropIA para consultar tu archivo. |

---

<a id="capitulo-4-crear-y-organizar-un-corpus"></a>
## Capítulo 4. Crear y organizar una colección de documentos

### 4.1. Crear, buscar y mantener colecciones

En **Colecciones** podés crear un espacio, buscarlo por nombre, editarlo o eliminarlo.
Las tarjetas muestran recuentos resumidos. Al abrir una colección, el panel de estadísticas ayuda a revisar el contenido registrado.

- **Buscar colecciones...** filtra los nombres de las colecciones.
- En una tarjeta, usá el control de edición para cambiar el nombre, la descripción o el **Contexto para la IA** y **Guardar**. **Cancelar** descarta los cambios del formulario.
- El explorador también permite filtrar colecciones, contraer el panel y crear una nueva. En una sola pantalla, **Ctrl+B** lo oculta o lo muestra. En vista dividida se abre encima del panel activo; el uso completo está en [pestañas y vista dividida](#pestanas-y-vista-dividida).
- No hay controles para ordenar manualmente las colecciones.
- Importar otro archivo crea un documento nuevo; no hay una acción para anexarlo a un documento existente.
- Eliminar el último documento de una colección no elimina la colección: queda vacía y podés seguir importando en ella. Una colección solo se borra cuando lo pedís.

> **Atención:** eliminar una colección borra sus documentos y datos asociados. Confirmá el nombre antes de aceptar. No hay una acción de deshacer: solo una [copia de seguridad](#copias-de-seguridad) anterior permite recuperarla.

<a id="contexto-ia"></a>
**Contexto para la IA.** Cada colección puede llevar un texto breve que describe el proyecto: tema, período, lugar, convenciones de transcripción y la forma correcta de escribir los nombres que aparecen (por ejemplo, «Actas del Concejo Deliberante de Mar del Plata, 1891. Grafía original. El intendente se llama Pedro Luro»). Lo leen el **Chat de investigación**, **Investigar** (cuando elegís colecciones a mano), la **corrección de OCR** (OCRC y lotes de corrección) y el **agente de Escritura**, que usa el de la colección principal del manuscrito. Ayuda a que el modelo no «corrija» grafías de época ni confunda nombres. Vacío, todo funciona como antes. Viaja con la sincronización si elegiste **Todo** y, como el resto del prompt, se envía al proveedor de IA que hace la tarea.

### 4.2. Importar archivos

Dentro de una colección, pulsá **Importar → Importar documentos** o arrastrá los archivos sobre ella. Se permite seleccionar varios archivos.

| Tipo | Extensiones que se pueden importar |
|---|---|
| PDF | `.pdf` |
| Imágenes | `.png`, `.jpg`, `.jpeg`, `.webp`, `.tiff`, `.tif` |
| Audio | `.wav`, `.mp3`, `.flac`, `.m4a`, `.aac`, `.ogg`, `.opus` |

EntropIA no importa directamente archivos `.txt`, documentos de Office ni el archivo JSON exportado desde una colección. El formato `.opus` permite importar notas de voz de WhatsApp o Telegram. Que un archivo se pueda importar no significa que sirva para reconocer texto: en Lite, OCRH reconoce imágenes PNG/JPG/JPEG y PDF. En Pro, para transcribir audio solo el motor local **Whisper** requiere el entorno Python de **Dependencias de IA**; **Parakeet** y **AssemblyAI** funcionan sin él.

Cada archivo importado se guarda como una copia en este equipo; el original que elegiste no cambia. Un PDF de varias páginas se abre hoja por hoja para elegir cuál consultar. Si una página del PDF trae texto digital de calidad suficiente, ese texto se guarda en el momento como **texto nativo** y ya se puede buscar; las páginas escaneadas quedan sin texto hasta que pidas OCR. Las fotos de cámara se muestran derechas según su orientación EXIF. Si importás otra vez el mismo archivo sin cambios, EntropIA puede omitirlo porque ya lo agregaste. Si ese archivo ya se está importando en la misma colección, espera a la primera operación: si queda guardado, la segunda no crea otro documento.

Durante la importación, **Resumen de importación** informa qué archivo se procesa, el avance y cuántos se importaron, omitieron o presentaron un error. Leé los nombres rechazados o el mensaje antes de volver a intentarlo.

**Comprobación:** el documento tiene que aparecer en la colección y abrirse en el visor. Un archivo omitido por duplicado no es un OCR fallido: son etapas diferentes. Si parte de la importación falla, revisá el resumen antes de repetir la selección completa.

<a id="internet-archive"></a>
### 4.3. Importar desde Internet Archive

Podés traer PDF e imágenes públicos de [archive.org](https://archive.org) sin descargarlos a mano. Abrí el diálogo desde **Inicio → Importar → Desde Internet Archive** o, dentro de una colección, desde **Importar → Importar desde Internet Archive**. El diálogo ocupa casi toda la ventana: a la izquierda, los **Resultados**; a la derecha, el **Registro seleccionado** con sus **Archivos**.

1. En **Descubrimiento**, elegí cómo encontrar el material:
   - **Buscar:** completá **Texto libre**, **Título**, **Autor** o los años **Desde el año** / **Hasta el año** y pulsá **Buscar en el archivo**. **Resultados por página** cambia cuántos se ven a la vez; **Anterior** y **Siguiente** recorren las páginas.
   - **Colección:** escribí el **Identificador de la colección** de Internet Archive (por ejemplo `opensource`) y, si querés acotar el recorrido, completá los filtros opcionales **Texto libre** y **Desde el año** / **Hasta el año** antes de pulsar **Explorar**.
   - **Enlace:** pegá un identificador o una dirección `https://archive.org/details/…` y pulsá **Abrir**.
2. En **Tipo de archivo**, marcá qué buscar: **PDF** (cualquier PDF), **PDF + texto** (solo los que Internet Archive publica con capa de texto OCR) o **Imágenes** (JPEG, PNG y TIFF originales). Hace falta al menos uno. Los resultados y los registros se filtran por esos tipos.
3. Elegí qué traer:
   - **Archivos sueltos:** tocá un resultado (o **Ver archivos**) y marcá los archivos en el panel derecho. Cada uno muestra su tamaño y si es el **original** o un **derivado**. Los marcados como **restringido**, **cifrado** o **privado** no se pueden importar.
   - **Registros enteros:** la casilla de cada resultado selecciona todos sus archivos de los tipos elegidos; **Seleccionar todos los registros de la página** marca la página entera.
   - **Toda la búsqueda:** **Seleccionar los N resultados** pone en cola todos los resultados, no solo los de la página. Internet Archive entrega hasta 10.000 por búsqueda; si hay más, se avisa cuántos entran. **Quitar la cola** la deshace.
   **Ver selección** muestra lo elegido; podés quitar un archivo antes de seguir. Pulsá **Continuar**.
4. En **Destino**, elegí una colección o **+ Nueva colección** y pulsá **Preparar importación**.
5. Revisá **Revisa la preparación**: cuántos archivos se importan, su tamaño y los **Duplicados**. Para un archivo que ya está en esta u otra colección, elegí en **Qué hacer** entre **Importar una copia independiente** u **Omitir**. Si la sincronización está activa con la opción **Todo**, se muestra el **Volumen sincronizado estimado**: cada PDF ocupa cerca del doble entre el original y sus páginas; una imagen se sincroniza una vez.
6. Pulsá **Iniciar importación**. Cada archivo se descarga, se verifica y se importa como cualquier PDF o imagen. Al terminar, **Importación terminada** detalla importados, omitidos y con error; **Abrir colección** te lleva a la colección.

**Importar por tandas.** Cuando pusiste en cola toda una búsqueda, EntropIA la importa de a tandas: prepara una (**Tanda de N registros · X de Y ya procesados**), la importa y sigue con la próxima. Si cerrás el importador o la aplicación, la cola queda en pausa; al volver a abrir el diálogo aparece **Importación por tandas pendiente** con **Continuar la cola** o **Descartar la cola**. Al terminar se indica **Toda la búsqueda quedó importada**.

Solo se hace una importación de Internet Archive por vez. Si cerrás el diálogo o la aplicación mientras se descarga una importación común, al volver a abrirlo aparece **Importaciones en curso → Retomar importación**. Igual que con tus archivos, la importación no ejecuta OCR: si el PDF trae texto digital legible, se guarda como texto nativo; las páginas escaneadas y las imágenes necesitan **OCRL**, **OCRH** o un lote. Revisá los derechos de uso de cada obra antes de reutilizarla.

<a id="paquetes-entropia-app"></a>
**Paquetes de EntropIA App.** Lo que relevás con la app móvil llega como un archivo `.entropia.zip`. Abrí **Inicio → Importar → Importar paquete de EntropIA App** y pulsá **Elegir paquete**. EntropIA revisa el paquete completo antes de escribir nada y muestra su **Huella** (ocho caracteres): comparala con la que muestra la app. Si el paquete tiene un problema de conjunto, no se importa nada; si el problema es de un solo ítem, ese se rechaza con su motivo y el resto se importa. Al pulsar **Importar**, el lote se convierte en una colección con su mismo nombre: las fotos y las páginas de cada documento quedan en orden, con la versión editada como versión actual y el original intacto; las entrevistas traen su audio, sus marcas y su consentimiento. Las entrevistas con consentimiento pendiente o denegado se saltean. Al final, el **Resultado de la importación** cuenta los importados, salteados y rechazados, y da el **Código de acuse** para compararlo con la app.

Volver a importar el mismo paquete no duplica nada. Una revisión nueva de un documento actualiza el que ya está; si la revisión quitó páginas, no se borran: pasan a un ítem aparte, **Páginas quitadas — <título>**, en la misma colección. Si el consentimiento de una entrevista no permite guardar el audio en la nube, ese audio no se sincroniza; si no permite un servicio de transcripción, solo se puede transcribir con un motor local.

### 4.4. Organizar fuentes

![Relación entre colección, documento, página/archivo y texto.](images/03-organizacion-corpus.svg)

Una organización sencilla puede ser:

- **Colección:** `Entrevistas sobre vivienda`.
- **Documento:** una entrevista, una fotografía o un informe.
- **Página o archivo:** el audio, la imagen o una hoja concreta de un PDF.
- **Texto:** texto reconocido en una página o palabras transcritas desde un audio.

Usá nombres de archivo claros antes de importarlos: el título inicial del documento se basa en ese nombre. No hay una opción para mover documentos entre colecciones ni para ordenar sus páginas manualmente.

### 4.5. Buscar dentro de una colección

En la colección, **Buscar documentos...** consulta nombres, datos y contenido indexado, no solo las tarjetas visibles. Puede mostrar coincidencias de escritura próximas identificadas como **Aproximado**. La lista carga más documentos al desplazarte. Para buscar en distintas colecciones, usá la barra superior o **Búsquedas**; ver [capítulo 7](#capitulo-7-buscar-informacion).

### 4.6. Exportar una colección

Abrí **Exportar** junto al buscador de documentos. **Exportar a EntropIA Web** envía la colección directamente a tu cuenta.

La colección ofrece dos descargas:

- **Descargar el texto de la colección** junta en un solo archivo el texto extraído de todos sus documentos, en orden: **Texto (.txt)**, **Markdown (.md)**, **PDF (.pdf)**, **Word (.docx)** o **CSV (.csv)**. Las páginas con texto nativo del PDF se marcan **(texto nativo del PDF)**; en el CSV, cada fila lleva **documento**, **archivo**, **origen** (`ocr` o `nativo`) y **texto**. Si ningún documento tiene texto, se avisa y no se descarga nada. Al terminar, un aviso confirma la ruta exacta donde quedó guardado el archivo (**Texto de la colección guardado en …**). Sirve para leer, compartir o llevar el corpus a otra herramienta de análisis.
- **Descargar archivo para EntropIA Web** guarda en un archivo los datos de la colección, sus documentos, textos y análisis. Podés sumar las imágenes y los PDF; los audios no viajan, sí su transcripción. Después subís el archivo en <https://hlab.com.ar/investigacion/importar-entropia>.

Ninguna de las dos sirve para reconstruir la colección en EntropIA. Para guardar todo, incluidos los archivos, usá las [copias de seguridad](#copias-de-seguridad).

### 4.7. Leer los indicadores de una colección

La cabecera resume documentos, tipos de archivo y resultados como **OCR**, **STT**, **Embed**, **NER** y **Triplets**. Usalos para orientarte antes de procesar; no sustituyen la revisión de cada página. La nube, el gráfico de palabras, las **Frases** y el grafo **Relaciones 3D** pertenecen a **Análisis textual**, explicado en el [capítulo 8](#capitulo-8-analizar-documentos-y-colecciones).

<a id="navegador"></a>
### 4.8. Navegar la web y guardar fuentes

El **Navegador** abre páginas web dentro de EntropIA y guarda lo que encontrás como **fuentes web** con su procedencia: dirección original y final, fecha y hora de consulta (UTC) y huella SHA-256. Abrilo con el botón **Navegador** de la barra superior.

![Captura del Navegador: una solapa abierta, los botones Atrás, Adelante, Recargar y de guardado junto a la barra Dirección, y la página web debajo.](images/EntropIA-Navegador.webp)

1. Escribí una dirección en **Dirección** y presioná Enter. Si lo que escribís no es una dirección, el Navegador lo busca en el buscador elegido (DuckDuckGo de fábrica; también Brave, Google o Startpage). Una solapa vacía muestra tus **Sitios guardados** como mosaicos con una miniatura de cada página: el Navegador la toma sola la próxima vez que visitás ese sitio y la renueva en cada visita (en macOS los mosaicos muestran un ícono). Tocá uno para abrirlo, usá el lápiz o la cruz que aparecen al pasar el cursor para editarlo o quitarlo, y **Agregar sitio** para sumar otro. Debajo de los mosaicos, **Buscador** cambia el buscador. **Atrás**, **Adelante** y **Recargar** funcionan como en cualquier navegador. Podés tener hasta 4 solapas; el botón **+** abre una nueva y cada solapa tiene su botón para cerrarla.
2. Para guardar lo que estás leyendo, pulsá **Capturar página** o, con texto marcado en la página, **Capturar selección**. Aparece un borrador con el texto, la dirección final y la huella; revisalo y pulsá **Guardar**, o **Descartar** si no lo querés.
3. Un PDF que descargás desde una página se verifica antes de ofrecerse: en **Descargas** aparece como **PDF verificado** y se guarda con **Guardar**. Si ya estaba entre tus fuentes, se indica **Ya está en tus fuentes** y no se guarda otra copia. Los archivos que no son PDF van a la **Carpeta de descargas**, que podés elegir con **Cambiar**; EntropIA no los abre.
4. **Fuentes guardadas** lista lo que guardaste y permite buscar por título, dirección o texto. Desde una fuente podés **Abrir en el navegador**, **Copiar dirección**, ver el PDF guardado, **Copiar a colección**, **Copiar a Zotero** o **Eliminar fuente**.

Las fuentes web no pertenecen a ninguna colección. **Copiar a colección** crea un documento nuevo e independiente, y **Copiar a Zotero** crea el elemento en la biblioteca que elijas; en ambos casos la fuente original no cambia, y borrarla no borra las copias. Si Zotero no está abierto, la copia queda en cola y se envía sola cuando responda. Si la página ya estaba en esa biblioteca, no se duplica: se vincula, y con una [clave de Zotero](#capitulo-16-configuracion-y-herramientas-generales) con permiso de escritura se completan los campos que le faltan, sin pisar ninguno que ya tenga datos.

En **modo normal**, el Navegador usa un perfil propio. Si el sitio ofrece **Recordarme**, sus cookies pueden mantener tu sesión al reiniciar EntropIA. El sitio decide cuándo vence la sesión. Esto no guarda ni autocompleta tu contraseña.

Para navegar sin conservar la sesión, usá **Abrir solapa de incógnito** y cerrá esa solapa al terminar. Cambiar de pestaña no la cierra. Los archivos que descargues y las fuentes que guardes se conservan en ambos modos.

En macOS anterior a 14 solo está disponible el modo incógnito.

Para cerrar las sesiones guardadas, elegí **Configuración → Mantenimiento → Navegador → Borrar datos de navegación** y confirmá. Se aplica al reiniciar EntropIA. Tendrás que volver a iniciar sesión en los sitios. No se eliminan tus colecciones, fuentes guardadas ni descargas.

Algunas direcciones y descargas se bloquean por seguridad; el motivo se muestra debajo de la barra de dirección. El Navegador está disponible en Windows, macOS y Linux; si en tu sistema la página no se muestra, el aviso **No se pudo abrir la página** indica el motivo.

---

<a id="capitulo-5-trabajar-con-documentos-y-assets"></a>
## Capítulo 5. Trabajar con documentos, páginas y archivos

![Captura de un documento: imagen original a la izquierda, herramientas del visor y panel de Notas a la derecha. Texto extraído cambia la vista central; Texto abre las acciones de procesamiento.](images/EntropIA-Documento.webp)

### 5.1. Abrir y recorrer un documento

Al abrir una tarjeta, el área principal muestra el visor y el panel de trabajo. Si un documento tiene varias páginas o archivos asociados, seleccioná la página o el archivo que necesitás en el explorador y usá **Página anterior**/**Página siguiente** para moverte.

Cada pestaña tiene su propia ruta, encima del contenido. Desde ahí podés usar **← Volver**, volver a **Colecciones** o a la colección actual y, con un documento abierto, **Documento anterior** y **Documento siguiente**. Esos controles pertenecen a esa pestaña.

### 5.2. Visor de PDF e imágenes

En la pestaña **Documento**, usá el primer botón de la barra para ubicarla arriba del visor o en el lateral. EntropIA recuerda la posición al cambiar de documento y al volver a abrir la aplicación. La barra ocupa como máximo dos filas o dos columnas. Si no ves todas las herramientas, desplazate con la rueda sobre la barra o usá las flechas del teclado una vez que tenga el foco.

Las herramientas disponibles dependen del tipo de página o archivo:

- **Mover imagen (mano):** desplazar la vista.
- **Acercar** y **Alejar:** cambiar el zoom del visor.
- **Herramienta de anotación rectangular** y **Herramienta de subrayado:** agregar marcas a la página.
- **Color de anotación:** elegir el color de la marca.
- **Recortar a la selección:** recortar la zona seleccionada.
- **Borrar región (relleno blanco):** cubrir con blanco la zona elegida.
- **Rotar 90° a la izquierda/derecha** y **Rotación fina**: orientar la página con el giro deseado.
- **Preprocesar:** corregir la inclinación de la página y, si están disponibles los modelos correspondientes, la orientación y la perspectiva.
- **Aplanar:** corregir la curvatura del papel, por ejemplo, junto al lomo de un libro. Requiere el modelo UVDoc.
- **Duplicar página:** crear una copia de la imagen o del PDF antes de continuar una edición.
- **Deshacer última edición** y **Rehacer última edición:** recorrer cambios recientes del visor.
- **Eliminar anotación seleccionada:** quitar la anotación marcada.

Las anotaciones se guardan con el documento. Si querés conservar una copia aparte antes de recortar o modificar la página, usá **Duplicar página**.

**En un PDF**, podés usar **Preprocesar** y **Aplanar** cuando la página actual se puede editar por separado. Si confirmás y la página cambia, EntropIA guarda una versión en el mismo documento. El original se conserva y podés usar **Deshacer** para volver a la versión anterior.

En la nueva versión, la página se convierte en una imagen y el texto nativo deja de ser seleccionable. Las anotaciones y el OCR previo se conservan, pero pueden quedar desalineados. Revisá las marcas en el visor y el texto reconocido en **Texto**.

### 5.3. Reproductor de audio

Para escuchar un audio, usá **Reproducir/Pausar**, la barra de posición, los saltos de **5 segundos** y el control de volumen. En la barra de posición, las flechas retroceden o avanzan 5 segundos; Inicio y Fin van a los extremos. Si falla la reproducción, distinguí un formato no compatible de un archivo movido o eliminado fuera de EntropIA. Conservá el original antes de probar una conversión.

### 5.4. Panel derecho del documento

- **Notas:** tópicos y observaciones ligadas al documento o a la página.
- **Texto:** acciones OCR/STT, corrección, resumen y campos editables de texto reconocido o transcripción.
- **Análisis:** preparar texto para búsquedas, reconocer nombres y proponer relaciones.
- **Mapa:** lugares asociados al documento.
- **Búsquedas:** encontrar palabras o explorar materiales parecidos.
- **Layout:** estructura detectada en la página, como títulos, texto, tablas y figuras; desde aquí también se [corrige una caja](#corregir-cajas) que el OCR cortó.
- **Metadatos:** datos descriptivos del archivo, campos que podés completar, las [versiones de la imagen](#versiones-de-imagen) y el [historial de procesos](#historial-de-procesos) del documento.

Podés ocultar el panel derecho y volver a mostrarlo con el control lateral.

**No confundas las dos entradas de texto:** **Texto extraído**, encima del visor, muestra el contenido digital; **Texto**, dentro del panel derecho, reúne las acciones para obtenerlo y trabajar con él. Si ves la imagen pero no los botones de OCR, abrí el panel derecho y elegí **Texto**.

**Copiar**, **Descargar** y **Restaurar OCR original** están en **Texto extraído sobre el visor**, para imágenes y PDF. El audio muestra allí su transcripción, pero no ofrece ese menú de descarga.

### 5.5. Layout, metadatos e historial de procesos

**Layout** muestra la estructura de una imagen o página PDF. La pestaña puede estar vacía si aún no hay secciones detectadas; la superposición se deshabilita sin datos. No hay layout de audio. Cuando hay resultados, podés filtrar **Todos**, **Títulos**, **Texto**, **Tablas**, **Figuras** o **Notas**. Seleccioná una sección para ubicarla en la página y ver sus detalles; desde el inspector podés copiar el texto, la ubicación o los datos en formato JSON. Mirar el layout no modifica ni verifica la exactitud del OCR.

<a id="corregir-cajas"></a>
**Corregir una caja que el OCR cortó o no detectó.** Con **OCRH**, GLM-OCR primero divide la página en cajas y después lee cada una. A veces una caja queda corta o un párrafo se queda sin caja, y ese texto falta en **Texto extraído**. Para recuperarlo:

1. En **Layout**, seleccioná el bloque afectado o, si el texto no tiene caja, el bloque que lo precede en la lectura.
2. En el inspector, en **Corregir caja**, elegí **Ajustar caja** para cambiar la caja de ese bloque, o **Nueva caja a continuación** para dibujar una caja nueva justo después de él.
3. Sobre el documento, la caja queda resaltada con manijas. Arrastrá un borde o una esquina para estirarla —por ejemplo, el alto hasta que entre todo el párrafo— o el interior para moverla. Podés ajustarla varias veces: todavía no se reconoce nada.
4. Pulsá **Reconocer texto de la caja**. **Cancelar** descarta la caja sin cambiar nada.

EntropIA recorta la página a esa caja y lee solo ese recorte con OCRL, en tu equipo. El bloque conserva su lugar en el orden de lectura, y una caja nueva va inmediatamente después del bloque elegido. El texto reconocido entra en **Texto extraído** en ese mismo lugar: reemplaza el texto anterior del bloque y respeta las correcciones que hayas hecho a mano en el resto. Si no encuentra el texto anterior (por ejemplo, porque reescribiste ese pasaje), lo coloca después del bloque anterior; si tampoco puede ubicarlo, lo agrega al final y te avisa para que lo muevas.

No necesita clave ni tiene costo. En Lite, si falta el paquete de OCRL, pregunta antes de descargarlo. Pro lee la caja con el **Motor de OCRL** elegido: PP-OCRv5 Latin, salvo que hayas elegido el de Lite y su paquete esté descargado. Si el layout cambió mientras editabas —por ejemplo, porque terminó otro OCR del mismo documento—, no se guarda nada y hay que volver a intentarlo. Como con una edición manual, la búsqueda se actualiza sola; las entidades y los tripletes que ya existían no se rehacen hasta que los pidas.

En **Metadatos**, consultá los datos del archivo. **Metadatos personalizados** permite agregar un campo, editar su valor o quitarlo. No cambia el archivo original.

<a id="versiones-de-imagen"></a>
**Versiones de una imagen.** Cada edición del visor (recorte, borrado, rotación) guarda un archivo nuevo y conserva los anteriores. En **Metadatos → Versiones de la imagen** ves la lista: **Original**, **Versión 1**, **Versión 2**…, con una miniatura, cuál es la **Actual** y cuál **Corresponde al layout** o **Corresponde al texto**. **Usar esta versión** vuelve a mostrar la elegida; no se borra ningún archivo. Si la imagen tiene anotaciones, EntropIA avisa que pueden no coincidir con la versión elegida y pide confirmar. El cambio queda en el historial de procesos.

EntropIA registra de qué archivo salió cada layout y cada texto, así que te avisa cuando no coinciden con la imagen que estás viendo:

- **Este layout corresponde a otra versión de la imagen** (con sus medidas): las cajas no se dibujan sobre otra imagen. **Volver a correr el layout** lo recalcula sobre la actual.
- **Este texto se extrajo de otra versión de la imagen**, en **Texto extraído**: **Volver a correr el OCR** reconoce de nuevo la versión actual.
- Si el texto tiene correcciones hechas a mano, antes de volver a correr el OCR EntropIA pregunta: **El texto tiene correcciones hechas a mano. Si volvés a correr el OCR, se reemplazan. ¿Continuar?** En un audio, **Transcribir de nuevo** pide confirmación siempre que ya exista cualquier transcripción (haya sido editada a mano o no), para no sobrescribir nombres de hablantes ni cambios, y guarda hasta 10 **Versiones anteriores** de forma local (no se sincronizan). Los lotes nunca pisan un texto corregido a mano.

Para revisar todo el archivo de una vez, usá **Configuración → Mantenimiento → Revisar versiones de imágenes** ([16.6](#mantenimiento)).

<a id="historial-de-procesos"></a>
**Historial de procesos.** Debajo de los metadatos, **Historial de procesos** lista cada proceso que sufrió el documento, del más reciente al más antiguo, para que puedas rastrear y auditar qué se hizo con él. Cada entrada muestra:

- el proceso y la fecha;
- la **Herramienta** que lo hizo y su versión, cuando se conoce (por ejemplo, GLM-OCR con la versión de su API);
- el **Modelo** y su versión, si intervino uno;
- la versión de **EntropIA** que lo ejecutó;
- los **Parámetros** (la región de un recorte, los grados de una rotación, la página, la cantidad de páginas…);
- **Entrada** y **Salida**: la huella SHA-256 del archivo o del texto antes y después. Se muestra abreviada; pasá el cursor para verla completa. Dos huellas iguales indican que el archivo o el texto no cambió.

Se registran la importación y la separación de un PDF en páginas; las ediciones del visor (recorte, borrado, rotación, rotación fina, deshacer y rehacer), el cambio de versión de la imagen, la reparación de versión desde Mantenimiento y el duplicado; el OCR, con el motor de cada página (en Pro, también los motores locales); la corrección de cajas; la edición manual del texto; el texto reemplazado por un [asistente externo](#asistentes-externos); la corrección con LLM y la restauración del original; la transcripción y su edición manual; y los embeddings, las entidades, los tripletes y los resúmenes.

**Recargar** vuelve a leer la lista y **Exportar JSON** guarda el historial completo, en orden cronológico, en el archivo que elijas, junto con los datos del documento.

> **Para tener en cuenta.** El historial queda en este equipo: no viaja con la [sincronización](#capitulo-15-sincronizacion-y-nube), así que cada equipo muestra los procesos que hizo él. Empieza con la versión 1.4.0, de modo que los documentos anteriores solo muestran lo que se les hizo después. La edición manual se agrupa por sesión: los guardados automáticos mientras escribís cuentan en una sola entrada, que indica cuántas veces se guardó. En la corrección, los resúmenes, las entidades y los tripletes figura el modelo configurado en **Model Params** al guardar el resultado (en Pro, el modelo local cuando lo usaste). Borrar un documento borra también su historial.

### 5.6. Eliminar un documento o una página

La papelera de una tarjeta elimina el documento completo y sus archivos y datos asociados. El control **Eliminar página activa**, junto a la ruta de esa pestaña, elimina solo la página o archivo seleccionado. La eliminación también lo quita de las otras pestañas que lo tenían abierto.

> **Atención:** antes de eliminar, revisá el nombre y la confirmación. Si la página o archivo está citado en Escritura, EntropIA avisa: la cita conserva el pasaje guardado, pero deja de poder abrir la fuente original. La eliminación no reemplaza una copia externa del archivo.

---

<a id="capitulo-6-obtener-texto-de-documentos"></a>
## Capítulo 6. Obtener texto de documentos

El texto permite buscar y analizar lo que aparece en una página o se dice en un audio. **La importación no inicia automáticamente el OCR ni la transcripción** (solo guarda el texto nativo de los PDF digitales). Abrí el documento y elegí **Texto**.

### 6.1. OCR de PDF o imagen

1. Seleccioná un PDF o una imagen compatible.
2. Abrí **Texto** y pulsá **OCRL** u **OCRH**.
3. Esperá a que finalice la solicitud.
4. Leé el resultado y contrastalo con la página original.
5. Corregí manualmente los errores relevantes si hace falta.

| Botón | En Lite | En Pro |
|---|---|---|
| **OCRL** (*Extraer texto*) | OCR local rápido: PP-DocLayoutV4 detecta el layout de la página y PP-OCRv6 Tiny lee el texto, en orden de lectura. Sin clave ni costo. La primera vez pregunta antes de descargar su paquete (67 MiB, una sola vez); después funciona sin conexión. | OCR local rápido: PP-DocLayoutV3 detecta el layout y PP-OCRv5 Latin lee el texto. Viene con la base de IA de Pro: sin otra descarga, clave ni costo, y sin conexión. En **Configuración → Motores → Motor de OCRL** también podés elegir el motor de Lite, más rápido, que se descarga una sola vez. |
| **OCRH** (*OCR de alta precisión*) | GLM-OCR por Internet; necesita la clave en **Configuración → APIs remotas**. Las tablas se muestran como tablas. | Según **Modo OCRH** (**Configuración → Motores**): **Local** (**GLM-OCR local** o **PaddleOCR-VL 1.6 GGUF** en GPU —NVIDIA, AMD, Intel o Apple con ≥4 GB de VRAM—, o **PaddleOCR-VL** en CPU), **GLM-OCR (z.ai)** remoto o **Automático** (prueba GLM-OCR remoto y, si falla o responde vacío, el local). |

**Todas las páginas.** En un documento de varias páginas (como un PDF), la pestaña **Texto** ofrece **Todas las páginas** junto a **OCRL** / **OCRH** para procesar de una vez todas las páginas que todavía no tienen texto. Saltea automáticamente las páginas ya reconocidas, las editadas a mano y las que ya están en cola, y al terminar muestra un aviso resumen con el resultado.

**Texto nativo y OCR.** Los PDF digitales ya traen su texto, que se guarda al importar. Pulsar OCRH (u OCRL) siempre pasa la página por el motor elegido y reemplaza ese texto nativo por el reconocido; útil cuando el texto digital está roto —por ejemplo, letras sin sentido porque las fuentes del PDF no traen su tabla de caracteres—. Si la página ya tenía correcciones hechas a mano, EntropIA pide confirmación antes de reemplazarlas.

Aunque se pueden importar archivos WebP/TIFF/TIF, GLM-OCR no acepta esos formatos de imagen. Convertí una copia a PNG/JPG antes de reconocerla con GLM-OCR. Cambiar solo la extensión del archivo no convierte su contenido.

### 6.2. Corregir o resumir el texto

| Acción visible | Para qué sirve | Requisito |
|---|---|---|
| **OCRC** | Reemplazar el texto extraído por una corrección automática. No pide aceptación previa. Revisá el resultado. Al pasar el cursor sobre el botón, el texto emergente indica qué motor va a correr. | Texto disponible y OpenRouter configurado. En Pro, con **Modo LLM** en **Local** o **Automático**, se prefiere automáticamente el **Corrector local (Qwen3-VL)** cuando está instalado y hay GPU con ≥6 GB de VRAM (aunque tengas clave de OpenRouter); si no hay ninguno disponible, el botón dice **Configurá OpenRouter o instalá el corrector local**. |
| **OCRR** o **Resumen** | Generar una síntesis del texto disponible. | OpenRouter configurado; en Pro, también el modelo local según **Modo LLM**. |
| **Restaurar OCR original** | Volver al texto OCR original disponible después de una corrección. | Que exista un original recuperable. |

La corrección y el resumen pueden omitir datos o cambiar el sentido. Si la colección tiene un [Contexto para la IA](#contexto-ia), la corrección lo lee para respetar grafías y nombres. **OCRC aplica el resultado al terminar**; el resumen se muestra por separado. Las páginas largas se corrigen por partes, para que el modelo no corte ni repita el texto. Compará nombres, cifras y citas con el documento. Para revertir OCRC, abrí **Texto extraído** sobre el visor y usá **Restaurar OCR original**. Si editaste el texto a mano después de corregirlo, preservá primero lo que quieras conservar.

### 6.3. Transcribir audio

1. Abrí el audio y comprobá que se pueda reproducir.
2. En el panel **Texto**, elegí **STT** para convertir la voz en texto.
3. Esperá la transcripción y revisá el texto junto al audio.
4. Corregí errores de nombres, turnos de habla o palabras dudosas.
5. Si está disponible, pedí un **Resumen** del texto transcripto.

**En Lite**, la transcripción usa AssemblyAI y requiere Internet y una clave de acceso; el audio necesario para la tarea se envía a ese servicio. En **Configuración → APIs remotas → AssemblyAI**, **Identificación de hablantes en audio de colección** activa o desactiva la separación de intervenciones.

**En Pro**, el **Modo STT** decide: **Local** (el audio no sale del equipo), **AssemblyAI** o **Automático** (local primero, AssemblyAI si hace falta). Con el modo local, el **Motor STT local** puede ser **Parakeet (rápido)** —Parakeet TDT, 25 idiomas, descarga el modelo una vez, unos 2,5 GB— o **Whisper** (faster-whisper, para idiomas que Parakeet no cubre). **Detectar hablantes** etiqueta cada tramo con **Hablante A**, **Hablante B**… (hasta 4, solo con Parakeet; descarga un modelo de diarización de unos 400 MB).

**Renombrar hablantes.** Cuando la transcripción tiene etiquetas de hablantes (de AssemblyAI o del motor local), **Renombrar hablantes** en el panel **Texto** permite reemplazar «Hablante A» por el nombre de la persona en todo el texto; **Aplicar nombres** guarda el cambio y **Ocultar** cierra el formulario. Revisá las atribuciones escuchando el audio: identificar turnos no confirma la identidad de una persona.

**Volver a transcribir.** Siempre que el audio ya tenga una transcripción —haya sido editada a mano o no—, **Transcribir de nuevo** pide confirmación antes de reemplazarla, para no sobrescribir nombres de hablantes ni cambios. La transcripción que se reemplaza no se pierde: queda, con sus nombres de hablante, en **Versiones anteriores**, debajo de la transcripción. Ahí cada versión muestra cuándo se reemplazó, con qué motor se hizo y su primera línea; **Restaurar** la vuelve a poner como transcripción actual, y la que estaba pasa a la lista. Se guardan las 10 más recientes de cada audio de forma local: cuando entra la undécima, se descarta la más vieja. Las versiones anteriores se guardan solo en este equipo: no viajan con la sincronización.

El dictado por micrófono usa el mismo motor (AssemblyAI en Lite; el del **Modo STT** en Pro) y no usa la identificación de hablantes. **Resumir la transcripción es otra tarea y necesita OpenRouter** (o, en Pro, el modelo local), además de disponer del texto.

### 6.4. Comprobar, copiar y descargar

1. Seleccioná la página o el audio y abrí **Texto** en el panel derecho.
2. Desplegá **Texto extraído** o **Transcripción** para editar. Los cambios se guardan tras dejar de escribir; también pueden actualizar la preparación para búsquedas y embeddings, que en Lite utiliza OpenRouter (en Pro, el motor de embeddings elegido).
3. Para leer el resultado con formato, elegí **Texto extraído** sobre el visor izquierdo.
4. En **imágenes y PDF con texto OCR**, usá allí **Copiar** o **Descargar → Markdown / PDF / Word (.docx)**. Al guardar, un aviso confirma la ruta exacta (**Guardado en …**).

**Audio:** esa vista permite leer la transcripción, pero no tiene el menú de descarga anterior. Para conservarla fuera de EntropIA, seleccioná y copiá manualmente el texto del campo editable a un archivo propio. Conservá también el audio original.

Si hay bloques de layout disponibles, consultalos en **Layout**. No es una verificación de exactitud: revisá la imagen original.

![Flujo: fuente, texto, revisión y búsqueda.](images/04-texto-y-busqueda.svg)

### 6.5. Si el texto no aparece

- Comprobá que abriste la página o el audio correctos y que la tarea terminó.
- Revisá el mensaje del servicio en **Texto**.
- Para buscar contenido, comprobá si hace falta **Análisis → INDEX**.
- Si el servicio no responde, revisá su clave y conexión en **Configuración → APIs remotas**. En Pro, revisá también el modo elegido en **Motores**, las descargas en **Modelos locales** y el entorno en **Dependencias de IA**.
- Si el aviso dice que el texto **se extrajo de otra versión de la imagen**, pulsá **Volver a correr el OCR** ([5.5](#versiones-de-imagen)).
- Si una foto está oscura, inclinada o borrosa, conservá el original y probá con una copia más clara y derecha.
- Si falta solo un párrafo o el final de un bloque, no repitas el OCR de la página: [corregí esa caja](#corregir-cajas) en **Layout**.

---

<a id="capitulo-7-buscar-informacion"></a>
## Capítulo 7. Buscar información

EntropIA tiene varias búsquedas. Elegí la que corresponda; no todas buscan lo mismo.

| Dónde | Qué busca | Cuándo usarla |
|---|---|---|
| **Buscar colecciones...** | Nombres de colecciones. | Encontrar un espacio de trabajo. |
| **Buscar documentos...** | Nombres, datos y contenido indexado de la colección abierta; puede incluir variantes aproximadas. | Localizar fuentes dentro de una colección. |
| **Búsqueda superior** | Hasta 20 documentos por nombre, metadatos o texto indexado del conjunto de colecciones y, en un grupo aparte, hasta 5 obras de la Biblioteca. | Encontrar uno o varios términos y abrir un documento u obra. |
| **Búsquedas → Buscar por texto similar (FTS)** | Hasta 10 documentos de distintas colecciones, mediante términos y posibles variantes de escritura. | Buscar contenido léxico, no formular una pregunta al modelo. |
| **Páginas similares** | Hasta 5 páginas o archivos relacionados con el seleccionado, con porcentaje de semejanza y vista previa. | Explorar fuentes por contenido parecido. |
| **Biblioteca → Buscar obras** y **Escritura → Obras** | Obras de Zotero sincronizadas por título, autor o significado; Obras también muestra pasajes con su página. | Encontrar bibliografía propia y citar una página concreta ([cap. 12](#biblioteca)). |
| **Chat de investigación** | Responde preguntas sobre texto reconocido en tus documentos, en la Biblioteca o en ambos, y puede mostrar las fuentes. | Pedir una explicación que puedas comprobar en las fuentes. |
| **Investigar** | Desarrolla una pregunta de investigación a partir de colecciones seleccionadas, la Biblioteca o ambas, y prepara un informe con fuentes. | Explorar una pregunta amplia paso a paso. |

### 7.1. Buscar una palabra o varios términos

1. Escribí un término en la búsqueda superior o en **Búsquedas**.
2. Revisá los títulos. En **Búsquedas** del documento, la colección se comprueba al abrir el resultado; no siempre figura en la lista.
3. Abrí el resultado y comprobá el fragmento en el documento original.
4. Si un OCR produjo una variante, probá también otras grafías o una parte distintiva de la frase.

La búsqueda léxica compara términos del título, los datos o el texto indexado y puede incluir variantes ortográficas próximas. Si no encuentra todos los términos juntos, puede ampliar a coincidencias parciales. **No equivale a buscar sinónimos ni a interpretar una pregunta.** Las comillas no garantizan una frase literal y no se ofrecen operadores booleanos avanzados. Para buscar contenido, primero obtené el texto y, si no aparece, pulsá **Análisis → INDEX**.

En **Búsquedas → Buscar por texto similar (FTS)** pueden aparecer hasta 10 documentos; esta lista es distinta de los resultados de la búsqueda superior. Cada resultado muestra su título, su colección y un fragmento del texto con las palabras encontradas resaltadas. Si el documento coincide solo por su título o sus datos, no muestra fragmento. Un resultado aproximado indica con qué variante se encontró.

### 7.2. Buscar materiales parecidos

Para encontrar páginas o archivos parecidos, seleccioná uno con texto y pulsá **EMBED** en **Análisis**. Después abrí **Búsquedas** y revisá la sección **Páginas similares**, que se carga al entrar: no es un botón adicional. La herramienta compara el contenido con otros materiales preparados. En Lite, generar embeddings necesita Internet y OpenRouter; en Pro pueden calcularse en el equipo con BGE-M3 local. Los dos producen vectores compatibles del mismo modelo.

Prepará también los otros materiales que querés comparar. Si solo una página tiene embeddings, no alcanza para encontrar otras semejantes. Para procesar varias colecciones, usá [Lotes](#capitulo-14-procesamiento-por-lotes).

La vista previa permite leer el fragmento y, cuando está disponible, volver al documento de origen. La semejanza sirve como pista para revisar; no demuestra que dos fuentes digan lo mismo.

### 7.3. Llegar desde el resultado a la fuente

Al abrir un resultado, comprobá el título, la colección y la página o archivo. Usá la ruta de navegación para volver. Si necesitás una lista de citas y fuentes, consultá [Chat de investigación](#capitulo-13-chat-y-agentes-de-entropia) o [Investigar](#capitulo-10-investigacion).

> **Importante:** FTS es una búsqueda léxica que puede incluir variantes de escritura; **Páginas similares** compara representaciones del contenido. Ninguna de las dos demuestra por sí sola que una fuente respalde una afirmación.

Para saber cómo ordena y compara cada buscador, consultá el [Anexo A. Algoritmos de búsqueda](#anexo-a-algoritmos-de-busqueda).

---

<a id="capitulo-8-analizar-documentos-y-colecciones"></a>
## Capítulo 8. Analizar documentos y colecciones

### 8.1. Acciones de análisis por documento

Abrí **Análisis** en el panel del documento. Los indicadores muestran si una acción está pendiente, en curso, completa o con error.

| Acción | Qué hace | Cuándo usarla y resultado |
|---|---|---|
| **INDEX** | Prepara el texto reconocido para que puedas encontrar sus palabras. | Usalo si no encontrás palabras que aparecen en el texto. Compara palabras, no busca sinónimos. |
| **EMBED** | Prepara una página o archivo con texto para compararlo con materiales parecidos. | Usalo antes de **Páginas similares**. En Lite requiere OpenRouter y conexión a Internet; en Pro puede usar BGE-M3 local. |
| **NER** | Propone nombres de personas, lugares, instituciones y fechas. | Revisá los resultados en **Entidades**; en Lite usa un servicio por Internet, en Pro puede usar spaCy local. |
| **TRIPLET** | Propone relaciones entre elementos; por ejemplo, quién hizo qué, con la oración de la que sale. | Revisá cada relación y corregí sus partes si es necesario. En Lite requiere OpenRouter; en Pro, también el modelo local. |

**INDEX** prepara el documento; **EMBED** trabaja con la página o archivo seleccionado. **NER** y los resúmenes usan la página seleccionada, o el documento cuando no hay selección. Primero obtené y revisá el texto. Un indicador inactivo no necesariamente significa que no existan resultados guardados: revisá también las listas antes de repetir una tarea.

### 8.2. Entidades, relaciones y mapa

En **Entidades** podés crear, editar o eliminar personas, organizaciones, lugares, fechas y otros elementos. Al editar una entidad también podés cambiar su tipo (por ejemplo, de **DATE** a **MISC**) con el selector que aparece junto al texto. Las propuestas de baja confianza pueden no mostrarse en la lista. En **Tripletas semánticas**, completá **sujeto**, **predicado** y **objeto**; ningún campo puede quedar vacío. Guardá con el control de confirmación o Enter y cancelá la edición con X o Esc. Para borrar una tripleta, el control pide confirmar con un segundo clic. Revisá cada relación contra la fuente.

**La oración de cada relación.** Al extraer tripletas, el modelo también devuelve la oración de la que sale cada una, y EntropIA la guarda. Al abrir una relación —desde el documento o desde [Relaciones 3D](#relaciones-3d)— el visor resalta esa oración en el texto y marca sus partes: **Sujeto**, **Vínculo** y **Objeto**. Con varias apariciones, **Aparición 1 de 3** y los botones **Anterior** / **Siguiente** las recorren. La leyenda explica qué encontró:

- **Literal en el texto:** las palabras están en la oración.
- **Inferido (subrayado punteado):** el modelo reconstruyó esa parte a partir de la oración.
- **En otra parte del documento (también resaltado):** la palabra aparece en otro lugar del texto.
- **Inferido por el modelo a partir del contexto, sin palabras que lo expresen en el documento:** no hay nada que resaltar; tratalo con más cuidado.
- **Referencia aproximada:** solo se encontró una entidad, no el vínculo; las tripletas viejas o hechas a mano no tienen oración guardada.

<a id="alias-de-entidades"></a>
**Alias de entidades.** Un mismo nombre suele aparecer escrito de varias maneras («C. Cuevas», «Carmela Cuevas», «Sra. Cuevas»). Para unirlas sin reescribir el texto:

1. En **Entidades**, junto a una mención, pulsá **Es la misma entidad que…**.
2. En **Nombre canónico**, escribí la forma correcta o elegí una de **Otras menciones de este documento**. La **Mención original (alias)** queda como está.
3. Pulsá **Guardar**.

Desde ese momento, las entidades del documento y Relaciones 3D leen el alias como el nombre canónico en todo el archivo, sin modificar ninguna mención. Un alias no puede apuntar a otro alias: elegí directamente el nombre final. En **Laboratorio → Alias** podés **Editar** o **Eliminar** los alias guardados. Los alias viajan con la sincronización si elegiste **Todo**.

**Historial de cambios.** Si corregís el OCR, editás el texto o reprocesás un documento, consultá **Laboratorio → Alias**. El historial queda solo en este dispositivo, incluso si sincronizás los alias. Cada extracción de entidades o tripletas puede figurar como **Pendiente**, **Completada** o **Reemplazada** por un cambio posterior.

Los alias guardados se conservan. **Activo** indica que la variante tiene menciones; **Sin menciones**, que ya no aparece. **Para revisar** señala menciones desactualizadas y **Conflicto de tipos**, tipos de entidad incompatibles. Los resultados anteriores al historial se conservan sin verificar hasta que cambia el texto. En las relaciones antiguas no se puede distinguir cuáles agregaste a mano.

En Pro, spaCy puede actualizar las entidades automáticamente en este equipo. Lite no envía texto automáticamente para actualizar los resultados. En ambas versiones, elegí **Revisar envío** y comprobá la página o el documento, la extracción, el proveedor y el modelo. **Confirmar envío** autoriza solo ese envío externo. Si falla, no se cambia de proveedor ni de modelo automáticamente.

En **Laboratorio → Alias**, usá **Tipo de entidad de los alias** para filtrar los alias guardados sin cambiar las sugerencias. Se tienen en cuenta tanto la variante como el nombre canónico. Si aparecen con varios tipos, el alias figura en cada uno. **Otros / sin tipo** reúne los que no tienen ninguna de las ocho categorías en el archivo.

**Sugerencias** es una sola lista con los grupos de todos los tipos de entidad, y cada grupo indica el suyo. En **Tipo de entidad de las sugerencias**, dejá **Todos los tipos** (la opción inicial, que puede demorar más en cargar) o elegí uno de los ocho. Este filtro es independiente: no cambia el de los alias guardados ni la categoría de las referencias.

Los alias se aplican a la **variante**, no al **nombre canónico**. Si una variante también figura como otro tipo de entidad, no podés unirla porque cambiarías la lectura de esas otras menciones. En cambio, un nombre canónico que ya figura como organización y como lugar puede recibir variantes exclusivas de la organización. Si cambiás el nombre canónico, se vuelve a comprobar qué formas se pueden unir.

Arriba, en **Tipo de entidad**, elegí la categoría de las referencias: **Personas**, **Lugares**, **Organizaciones**, **Fechas**, **Años**, **Meses**, **Días** u **Horas**. Esa selección no filtra las sugerencias ni vuelve a extraer entidades de los documentos.

- **Personas:** pulsá **Nombres de referencia**, **Pegar o importar una lista** o **Criterios de coincidencia** para abrir o cerrar cada sección. Las tres empiezan plegadas.
- **Lugares:** consultá el catálogo local de GeoNames. Incluye países, capitales, ciudades de al menos 100.000 habitantes y localidades argentinas. Una ciudad y su país no son variantes del mismo lugar.
- **Organizaciones:** revisá los nombres completos. No des por sentado que una sigla identifica a una única organización.
- **Fechas y horas:** se comparan expresiones equivalentes con la misma precisión. Por ejemplo, «14:30» y «2:30 p. m.» indican la misma hora. Un mes solo no equivale a una fecha completa.

Las referencias y los descartes se guardan por categoría en este dispositivo. Los alias aceptados siguen aplicándose por texto en todo el archivo. Si una misma forma aparece en tipos distintos, revisá las menciones antes de unirlas.

**Alias de entidades**, **Sugerencias** y **Coincidencias descartadas** tienen buscadores, filtros y páginas independientes de hasta 10 registros. La búsqueda abarca todas las páginas de esa lista. Podés filtrar los alias según si el nombre canónico figura entre los de referencia, las sugerencias también según si tienen dudas y los descartes según si son pares o grupos.

Para revisar una propuesta en **Sugerencias**:

1. Abrí el grupo y elegí el **Nombre canónico**. Desplegá el puntaje de una variante para ver qué datos se tuvieron en cuenta.
2. Revisá los nombres; las acciones dependen del tipo del grupo. En **Personas**, usá **Quitar** para excluir un nombre o **Agregar variante** para incorporar uno que falta; las variantes en **Dudas** no se unen mientras sigan en esa sección. En los demás tipos, podés **Unir** o **Descartar** cada nombre por separado.
3. Pulsá **Aceptar** para guardar las asociaciones indicadas o **Descartar** para rechazar el grupo. Los descartes se guardan en este dispositivo. Para restaurarlos, elegí arriba la categoría del grupo y abrí **Coincidencias descartadas**.

**Revisar una posible sigla.** En **Organizaciones**, una fila marcada **Posible sigla** dentro de **Sugerencias** propone que una sigla y un nombre completo son la misma organización, por ejemplo **CGT** y **Confederación General del Trabajo**. Solo aparece si coinciden las iniciales y, además, los dos nombres comparten documentos o entidades relacionadas.

1. En el buscador de **Sugerencias**, escribí la sigla o el nombre completo: con cualquiera de los dos encontrás la fila.
2. Revisá los datos: iniciales coincidentes, documentos compartidos, entidades relacionadas en común, períodos y otros significados posibles. El puntaje es una guía, no una probabilidad.
3. Comprobá en los documentos que se trata de la misma organización. Una misma sigla puede nombrar a varias.
4. Pulsá **Revisar unión** para abrir el mismo diálogo de **Unir grupos**, que se explica abajo, o **Descartar coincidencia** si no corresponde.

Nada se une automáticamente: solo se guarda cuando confirmás en ese diálogo. **Sin períodos para comparar** es un dato neutro: no suma ni resta puntaje.

**Unir grupos que nombran a la misma entidad.** Una sigla y su nombre completo pueden quedar en grupos separados. Por ejemplo, para reunir **CGT** y **Confederación General del Trabajo**:

1. En **Sugerencias**, abrí el grupo de la organización y pulsá **Unir grupos**.
2. En **Buscar grupos**, escribí `Confederación General del Trabajo`. La búsqueda recorre todas las páginas y solo ofrece grupos del mismo tipo de entidad. Pulsá **Agregar** en cada grupo que corresponda.
3. Elegí un único **Nombre canónico**, por ejemplo **Confederación General del Trabajo**.
4. Revisá las dos listas: **Variantes que se van a unir** y **Pendientes: no se unen**. Las pendientes se muestran para que las veas, pero no se unen automáticamente.
5. Pulsá **Unir variantes**. Hasta entonces no se guarda nada; **Cancelar** cierra sin cambios.

> **No unas una regional con la central por accidente.** Buscar `CGT` también puede mostrar **CGT Regional Mar del Plata**, que es otra organización: no la agregues o, si ya está entre los **Grupos seleccionados**, pulsá **Quitar**. Leé el nombre completo de cada grupo antes de confirmar y, si dudás de qué organización nombra una sigla, comprobalo en los documentos. Las distintas grafías de la regional se unen aparte, con su propio nombre canónico.

Una variante queda pendiente, por ejemplo, si descartaste antes esa coincidencia, si corresponde a otro nombre de referencia o, en **Lugares**, si nombra otro lugar o varios lugares comparten el nombre. Si ninguna variante que se pueda unir conecta dos grupos distintos, no hay nada que confirmar. Si el archivo cambió desde la vista previa, no se guarda nada y tenés que revisar la selección de nuevo. Para deshacer una unión, eliminá sus alias en **Alias de entidades**.

La pestaña **Mapa** muestra lugares asociados al documento. Podés seleccionar un marcador, ajustar la ubicación y guardarla, o restablecerla cuando esté disponible. Ver el mapa y buscar lugares requiere Internet. Comprobá que cada lugar corresponda a la fuente.

### 8.3. Análisis textual de una colección

Dentro de una colección, abrí el panel lateral con **Mostrar análisis textual**. Este panel cuenta palabras de textos reconocidos y transcripciones guardadas y dibuja las relaciones ya extraídas; no genera resúmenes ni interpreta los documentos.

![Detalle del análisis textual de una colección: nube de palabras, gráfico de frecuencias y pestañas Visualización y Parámetros.](images/EntropIA-Analisis-detalle.webp)

- **Visualización:** nube **Top N palabras** y gráfico **Top 20 palabras**. Cada gráfico puede descargarse como PNG.
- **Frases:** frases frecuentes, palabras asociadas y árbol de palabras; se explica en [8.5](#frases).
- **Relaciones 3D:** grafo de las relaciones de la colección; se explica en [8.4](#relaciones-3d).
- **Parámetros:** en **Visualización textual**, elegir entre 20 y 100 términos para la nube (50 inicialmente) y agregar **Stopwords personalizadas** separadas por espacios, comas o punto y coma; en **Relaciones 3D**, ajustar qué muestra el grafo y cómo se dibuja ([8.4](#relaciones-3d)). Estas preferencias se conservan por colección en este equipo.
- **Ocultar análisis textual:** cerrar el panel.

Si todavía no hay texto reconocido o transcripciones, la colección no tiene palabras para contar. Primero revisá el texto de sus documentos. El recuento usa los textos guardados en este equipo y no necesita una clave de IA.

**Lectura recomendada:** una palabra grande aparece muchas veces; no necesariamente es la idea más importante. Revisá **Parámetros** para excluir términos de relleno y contrastá los resultados con documentos concretos. Los errores de OCR también cuentan como palabras.

<a id="relaciones-3d"></a>
### 8.4. Relaciones 3D de una colección

La pestaña **Relaciones 3D** del panel de análisis dibuja, en tres dimensiones, las tripletas de la colección: cada nombre (sujeto u objeto) es un punto y cada relación una línea con su vínculo. Un mismo nombre escrito con otras mayúsculas o espacios cuenta como un solo punto, y los [alias](#alias-de-entidades) se dibujan con su nombre canónico.

1. Primero extraé relaciones: **TRIPLET** en cada documento o **Tripletes** en [un lote](#capitulo-14-procesamiento-por-lotes). Sin tripletas, la pestaña indica **Todavía no hay relaciones**.
2. Abrí la colección, pulsá **Mostrar análisis textual** y elegí **Relaciones 3D**. Arriba se resume cuántos nombres y relaciones hay. La red arranca encuadrada entera y se ajusta al panel; **Ampliar el panel al ancho completo** le da toda la ventana y **Volver el panel a la mitad** la devuelve.
3. Arrastrá para girar el grafo y usá la rueda del mouse para acercarte. Pasá el cursor por un punto o una línea para leerlo. Una relación que el texto repite muestra cuántas veces (**×3**).
4. Hacé clic en un punto para abrir su detalle: se resaltan el nombre y sus vínculos, y **Relaciones** lista sus tripletas, separadas en **En la red** y **No dibujadas en la red** (las que dejó afuera un máximo o un filtro de **Parámetros**; se pueden abrir igual). **Agregar todas sus relaciones a la red** suma las ocultas de ese nombre y **Volver a la red filtrada** las saca.
5. Para ir al texto: **Ver dónde aparece en el texto** (en un nombre), **Ver esta relación en el texto** (en una línea) o **Ver el pasaje con esta relación resaltada** (en una tripleta de la lista). Se abre el documento con la oración resaltada ([8.2](#capitulo-8-analizar-documentos-y-colecciones)) y, con **← Volver**, regresás al grafo donde lo dejaste. **Cerrar el detalle** vuelve a la red completa.
6. **Guardar la red para Gephi (.gexf)** descarga la red visible como archivo GEXF, para analizarla en [Gephi](https://gephi.org) u otra herramienta de redes.

**Ajustar la red.** En **Parámetros → Relaciones 3D** (los cambios solo afectan lo que se ve; las entidades y relaciones guardadas no cambian; **Restaurar predeterminados** vuelve al inicio):

| Grupo | Ajustes |
|---|---|
| **Qué se muestra** | **Máximo de entidades visibles**, **Máximo de relaciones visibles**, **Mínimo de conexiones por entidad**, **Mínimo de apariciones como sujeto** y **como objeto**, **Mínimo de repeticiones por relación**, **Incluir nodos aislados**. Cada entidad que entra lo hace con todas sus relaciones; si hay que recortar, entran primero las más conectadas. |
| **Representación** | **Tamaño de los nodos**, **Opacidad de las relaciones**, **Mostrar flechas**, **Mostrar el vínculo al pasar el mouse**. |
| **Exploración** | **Distancia entre nodos conectados**, **Fuerza de repulsión**, **Tiempo de acomodamiento (segundos)**, **Rotación automática** y **Algoritmo de disposición**: **Fuerzas** (la disposición general), **Comunidades** (las entidades muy conectadas se separan y sus vecinos se agrupan alrededor) o **Radial jerárquico** (anillos desde los sujetos que inician relaciones hacia los objetos que las reciben). |

Cuando un ajuste oculta nombres, el grafo lo dice (por ejemplo, **Se ocultan 12 nombres por los umbrales mínimos**). El grafo usa las tripletas guardadas en este equipo y no necesita una clave para dibujarse. Las relaciones son propuestas del modelo: corregilas en **Análisis → Tripletas semánticas** de cada documento y volvé a abrir la pestaña.

<a id="frases"></a>
### 8.5. Frases y palabras asociadas

La pestaña **Frases** del análisis textual trabaja sobre el mismo texto que la nube de palabras, en este equipo y sin claves:

- **Frases frecuentes:** las secuencias de palabras que más se repiten en la colección. **Palabras por frase** elige su largo, de 2 a 5. Si nada se repite con ese largo, se indica.
- **Una palabra en contexto:** escribí una **Palabra** (por ejemplo `guerra`).
  - **Palabras asociadas** lista las que aparecen cerca de ella más de lo esperable por azar, con cuántas veces aparecen cerca y su puntaje **G²** (log-verosimilitud): cuanto más alto, más fuerte la asociación.
  - **Árbol de palabras** muestra qué viene **Después** o **Antes** de esa palabra, ramificado por frecuencia: sirve para ver sus usos y fórmulas habituales.

Las **Stopwords personalizadas** de **Parámetros** también se excluyen acá. Como en la nube, los errores de OCR cuentan como palabras y una asociación fuerte es una pista para leer las fuentes, no una conclusión.

---

<a id="capitulo-9-notas-y-topicos"></a>
## Capítulo 9. Notas y tópicos

### 9.1. Clasificar con tópicos

En **Notas**, usá **Tópicos** para asignar palabras clave al documento, como `censo`, `trabajo` o `vida cotidiana`. Escribí un tópico y confirmalo con Enter o coma. Podés elegir sugerencias existentes y quitar un tópico con su control correspondiente.

### 9.2. Crear y editar notas

![Detalle de Notas en un documento: campo de tópicos, editor con formato y dictado, botón para guardar y lista de notas.](images/EntropIA-Notas-detalle.webp)

1. Abrí la página o el archivo al que se refiere tu observación.
2. En **Notas**, buscá el editor bajo el encabezado **Agregar nota**; ya está abierto, no hay que pulsar ese título.
3. Escribí en **Escribí una nota...** y usá el editor para aplicar negrita, cursiva, títulos, listas, citas o enlaces.
4. Pulsá **Guardar nota**.
5. Para leer una nota anterior, abrila en la lista. **Editar nota** permite cambiarla; **Eliminar nota** pide confirmación.

La nota nueva se asocia a la página o archivo activo; solo sin selección queda en el documento. Los tópicos clasifican el documento. Al cambiar de página, revisá sus notas. Para dictar, pulsá **Iniciar dictado**; necesitás permiso de micrófono y, en Lite, AssemblyAI configurado (en Pro, el motor del **Modo STT**). Las notas requieren **Guardar nota**, a diferencia del guardado automático del manuscrito.

### 9.3. Reutilizar notas al escribir

En **Escritura → Notas**, buscá una nota, abrila y revisá su origen. **Insertar como texto** copia el contenido como texto independiente. **Insertar como vínculo** agrega un enlace para volver a consultarla. El panel busca notas de todos tus documentos; no permite limitar la búsqueda a las colecciones de un manuscrito.

Si la nota vinculada cambia o desaparece, Escritura muestra su estado y conserva el texto del manuscrito. Si la nota ya no existe, el vínculo no puede abrirla.

También podés seleccionar una frase del manuscrito y usar **Guardar la selección como nota**; luego elegís el documento al que corresponde. Esta acción crea una nota, no una cita bibliográfica.

---

<a id="capitulo-10-investigacion"></a>
## Capítulo 10. Investigación

**Investigar** permite plantear una pregunta, elegir dónde buscar —tus colecciones, tu Biblioteca de Zotero o ambas— y obtener un informe acompañado de fuentes. Es diferente de una búsqueda por palabra y del chat breve del capítulo 13.

![Recorrido general desde fuentes y notas hasta escritura.](images/05-investigar-y-escribir.svg)

### 10.1. Crear una investigación

![Captura de Investigar: investigaciones anteriores a la izquierda y formulario Nueva investigación con Modelo, Buscar en y Alcance de colecciones a la derecha.](images/EntropIA-Agente.webp)

1. En la barra superior, abrí **Agente de investigación**; la página se titula **Investigar**.
2. En **Nueva investigación**, escribí una pregunta concreta y, si querés, un título.
3. En **Modelo**, dejá el modelo general de OpenRouter o buscá otro en la lista: con el desplegable vacío aparecen primero los sugeridos y al escribir filtra todo el catálogo de OpenRouter por identificador y nombre, hasta 50 coincidencias. Con las flechas recorrés las opciones, **Enter** elige y **Esc** vuelve al valor anterior. Solo se puede elegir un modelo del catálogo. El trabajo conserva ese modelo en todos sus pasos y el encabezado de la investigación lo muestra. Siempre usa OpenRouter, también en Pro. El catálogo necesita la clave de OpenRouter guardada; sin ella, el campo indica cómo ir a **Configuración**.
4. En **Buscar en**, elegí **Corpus** (tus colecciones), **Biblioteca** (las obras de Zotero sincronizadas, ver [12.4](#biblioteca)) o **Ambos**. Con Biblioteca, el menú **Bibliotecas de Zotero** permite elegir cuáles usar.
5. Si buscás en el corpus, abrí **Alcance de colecciones**. EntropIA propone las colecciones que ya tienen fragmentos; revisá la selección, agregá o quitá colecciones y usá **Seleccionar todas** si corresponde.
6. Pulsá **Investigar**. El trabajo se abre automáticamente para seguir el proceso. Después podés retomarlo desde **Investigar → Anteriores**, seleccionando su tarjeta.

Prepará antes el texto y los fragmentos de tus documentos. El alcance debe incluir material procesado: **si todas las colecciones seleccionadas tienen cero fragmentos, la investigación no comienza**, y con **Biblioteca** hace falta al menos una biblioteca sincronizada y elegida. Si solo parte del material está procesado, revisá las carencias de cobertura del informe.

### 10.2. Acompañar el proceso

Durante el trabajo, la vista puede pedir intervención:

- **Preguntas antes de armar el informe:** respondé al menos una; las vacías quedan como no respondidas. **Editar diseño** permite ajustar **Hipótesis**, **Alcance** y **Criterios de cierre**. Si editás el diseño, completá los tres apartados y al menos un criterio, uno por línea. Pulsá **Responder y seguir**.
- **Búsquedas antes de ir al corpus:** revisá por separado **Búsquedas** y **Consultas bibliográficas**. **Aprobar y buscar** acepta el plan; **Editar búsquedas** permite modificar una consulta por línea y **Guardar y buscar** inicia el plan modificado.
- **Pausar → Ajustar presupuesto:** permite cambiar **Llamadas LLM** y **Costo máximo**. No pueden ser inferiores a lo ya consumido. El costo vacío significa **Sin límite**. Pulsá **Guardar presupuesto** y luego **Continuar**.
- **La investigación se detuvo por un error:** si un paso falla, el trabajo queda en pausa y muestra el mensaje tal como lo dio el motor. **Reintentar** lo reanuda desde ese paso. Cuando un lote de archivo es demasiado grande, el motor lo reintenta solo con menos texto; la actividad de la investigación lo indica en una línea, y no es una limitación del informe.
- **Cancelar** detiene el trabajo, pero no lo borra. La pausa o cancelación puede esperar a que termine el paso en curso. Al reabrir la aplicación, los trabajos que estaban ejecutándose quedan pausados y requieren **Continuar**.

**Alcance del plan:** las búsquedas del corpus se limitan a las colecciones elegidas. Las **Consultas bibliográficas** pueden consultar Zotero local y **OpenAlex por Internet**; obtienen metadatos bibliográficos, no el texto completo de las obras. Si no querés ejecutarlas, vaciá ese campo antes de **Guardar y buscar**.

En Lite y en Pro, **Investigar** necesita Internet y OpenRouter; no usa el modelo local de Pro ni el respaldo de Vercel. Si elegiste colecciones a mano, su [Contexto para la IA](#contexto-ia) se agrega a la pregunta. La pregunta, respuestas de encuadre, contexto recibido del Chat y pasajes utilizados pueden enviarse al proveedor. Las consultas bibliográficas también salen hacia OpenAlex. Revisá el plan antes de aprobarlo si trabajás con material sensible.

### 10.3. Leer y comprobar el informe

![Captura de un informe de Investigación: cobertura por colección, advertencia sobre sus límites, encuadre acordado y una fuente abierta a la derecha con el pasaje citado.](images/EntropIA-Investigacion.webp)

El informe puede incluir el planteo, cobertura por colección, hallazgos, limitaciones y **Fuentes citadas**. Revisá los avisos de fuentes sin texto o cobertura insuficiente.

Si algún paso no salió bien, el informe lo avisa en palabras simples y nombrando el paso (**Planificación de la investigación**, **Lectura de documentos**, **Lectura de la bibliografía**, **Redacción de secciones**, **Verificación de afirmaciones**…): por ejemplo, que la respuesta del modelo se cortó por largo —y que conviene subir el **Tope de salida** en **Configuración → Agente**— o que devolvió un formato que el programa no entiende —y que conviene probar un modelo más capaz—. Esa parte del informe puede estar incompleta. **Detalle técnico** muestra el mensaje original.

1. Seleccioná una cita `[n]` para leer el pasaje y los datos de la fuente.
2. Usá **Abrir el documento** para regresar al material local cuando esté disponible.
3. Contrastá la afirmación con la página, el audio o el texto original. Una cita no garantiza que el informe haya interpretado bien la fuente.
4. **Editar → Guardar** cambia la sección manualmente. Queda marcada como **Editada por el historiador: el texto no pasó por la verificación**.
5. **Reescribir** abre **Indicación para el redactor**. Al enviar la instrucción, una respuesta válida sustituye la sección; no hay aceptación posterior como en el agente de Escritura. Revisá el texto resultante.

> **Atención:** una reescritura utiliza la evidencia del informe, no incorpora fuentes nuevas y **suma costo incluso si el presupuesto ya estaba agotado**. Descargá una copia antes si querés conservar la redacción anterior.

Al crear la investigación no hay un selector de proyecto ni presupuesto inicial: los límites se ajustan después, al pausar. El alcance de colecciones se aplica al corpus; no debe confundirse con la Biblioteca ni con las consultas bibliográficas del plan.

### 10.4. Guardar o eliminar una investigación

En el encabezado del informe, pulsá **Descargar** y elegí Markdown, HTML o Word (`.docx`); no se ofrece PDF. Para volver a un trabajo, abrí su tarjeta en **Anteriores**. **Borrar la investigación → Borrar** elimina el informe y su información asociada sin deshacer; si sigue en curso, cancelalo primero. Conservá una descarga antes de borrarlo.

Con la [sincronización](#capitulo-15-sincronizacion-y-nube) activa y la opción **Todo**, las investigaciones terminadas o fallidas viajan a tus otros equipos con su informe; las que siguen en curso se quedan en el equipo donde corren. Borrar una investigación sincronizada la borra también en los otros equipos.

---

<a id="capitulo-11-escritura"></a>
## Capítulo 11. Escritura

**Escritura** sirve para redactar un manuscrito y consultar tus documentos, tu Biblioteca de Zotero, las notas y la ayuda contextual desde un mismo espacio.

### 11.1. Crear y abrir un manuscrito

![Captura de Escritura: lista de manuscritos existentes y botón Documento nuevo en la esquina superior derecha.](images/EntropIA-Escritura.webp)

1. Abrí **Escritura** desde la barra superior. Si ya está abierta en otra pestaña, EntropIA te lleva a esa pestaña.
2. Desde la lista, pulsá **Documento nuevo** para crear y abrir un manuscrito. Para continuar uno existente, elegí su tarjeta en vez de crear otro.
3. Escribí el título en la parte superior y confirmalo con Enter o al salir del campo.

El acceso **Inicio → Escribir** puede reutilizar el manuscrito abierto si sigue vacío y con el título predeterminado. **Documento nuevo** de la lista de Escritura sí crea otro.

La vista actual no importa un DOCX o un Markdown como manuscrito. Si ya tenés texto en otro archivo, podés copiarlo y pegarlo en un documento nuevo.

### 11.2. Escribir y navegar

![Captura de un manuscrito: Esquema a la izquierda, editor central, estado Guardado y panel de investigación con la pestaña Corpus y una búsqueda.](images/EntropIA-Escrito.webp)

El espacio reúne **Esquema**, el manuscrito y el panel de investigación. Usá **Mostrar u ocultar el esquema** y **Mostrar u ocultar el panel de investigación**, o arrastrá sus separadores. Si falta ancho, el esquema puede cerrarse automáticamente. **Volver a los documentos** regresa a la lista y **Más herramientas** muestra opciones que no entran en la barra.

- El editor permite aplicar formato, títulos, listas, citas en bloque, notas al pie, enlaces, tablas, imágenes y alineación.
- **Buscar:** dentro del manuscrito, Ctrl+F abre o cierra la búsqueda. Enter/Shift+Enter recorren coincidencias; **Reemplazar por**, **Reemplazar** y **Reemplazar todo** permiten cambiarlas. Esc cierra.
- **Imágenes:** usá **Insertar imagen**, pegá o arrastrá un PNG, JPG/JPEG o GIF. Seleccioná la imagen para alinear, redimensionar y completar **Texto alternativo**. El **Pie de foto** es texto visible debajo, distinto de la descripción alternativa.
- **Tablas:** desde **Controles de tabla**, agregá o quitá filas y columnas, o elegí **Eliminar tabla**.
- **Esquema** muestra títulos de nivel 1 a 3. Seleccioná uno para saltar a esa sección; podés cambiar su título, moverla, agregar otra debajo o eliminarla con su contenido.
- **Dictado:** ubicá el cursor antes de iniciarlo; el resultado se inserta allí o reemplaza la selección. Requiere permiso de micrófono y, en Lite, AssemblyAI e Internet; en Pro usa el motor del **Modo STT**. Se puede deshacer como una edición normal.

### 11.3. Guardado automático, revisiones e historial de versiones

El manuscrito se guarda automáticamente; no hay un botón para guardarlo manualmente. La barra muestra **Guardado**, **Guardando**, **Cambios pendientes** o **Error de guardado**. Al cambiar de documento, salir de Escritura o cerrar su pestaña, EntropIA intenta guardar lo pendiente. Igual esperá a ver **Guardado** antes de cerrar la aplicación. El número junto a **Revisión** cuenta los cambios guardados. Si el guardado falla, usá **Reintentar** cuando aparezca y conservá una copia del texto importante antes de cerrar.

<a id="historial-de-versiones"></a>
Además, Escritura guarda versiones anteriores del manuscrito: una cada diez minutos de trabajo, otra antes de recibir cambios de otra cuenta y otra antes de restaurar. Se conservan las 50 más recientes de cada manuscrito.

1. Con el manuscrito abierto, pulsá **Historial de versiones** en la barra (el ícono del reloj).
2. La lista muestra cada versión con su fecha y su motivo: **Guardado automático**, **Antes de recibir cambios de otra cuenta** o **Antes de restaurar otra versión**.
3. Elegí una para leerla. La vista previa es de solo lectura.
4. Si querés volver a ese texto, pulsá **Restaurar esta versión**. No se pierde nada: lo que tenías antes queda guardado como otra versión.

**Restaurar un solo apartado.** Si solo querés recuperar una sección, elegila en el menú **Apartado** del historial (los apartados son los títulos del **Esquema**; **Todos los apartados** vuelve a la lista completa). La lista se reduce a las versiones que cambiaron ese apartado —si ninguna lo cambió, se indica **Ninguna versión cambió este apartado**—. Elegí una versión y pulsá **Restaurar solo este apartado**: solo esa sección vuelve a como estaba y el resto del manuscrito queda igual. Lo que cambia se guarda como otra versión. Si el apartado ya no existe en la versión o en el manuscrito actual, EntropIA lo avisa y no restaura nada.

Una restauración es un cambio más: si el manuscrito está sincronizado o compartido, llega a tus otros equipos y a la otra cuenta. Si eliminaste un manuscrito, pasa a la **Papelera** (al pie de la lista de Escritura) con su contenido y su historial, y podés recuperarlo con **Restaurar** ([11.6](#capitulo-11-escritura)); solo el borrado definitivo desde la Papelera es irreversible.

### 11.4. Consultar tus documentos y citar una fuente

Con un manuscrito abierto, mostrá el panel de investigación y elegí **Corpus → Buscar en el corpus**. Busca localmente texto ya reconocido y transcripciones, sin ejecutar OCR ni llamar a IA por cada búsqueda. Muestra hasta 20 resultados y no tiene selector de colecciones. **Incluir coincidencias aproximadas** permite variantes de escritura.

Ubicá el cursor donde querés citar, abrí un resultado, elegí **Archivo/Archivos** o la página —si hay una sola, se abre directamente— y seleccioná el pasaje dentro del texto. Pulsá **Insertar como cita**. El botón necesita un manuscrito abierto y una selección válida. Si no se puede ubicar la selección, volvé a marcar un pasaje; no se inserta una cita a otro texto por aproximación.

La cita mantiene el vínculo con el documento y el pasaje. Si la fuente cambia, EntropIA avisa y no resalta un texto distinto como si fuera el fragmento original. Al descargar el manuscrito (Markdown, HTML o Word), cada cita del corpus incluye el nombre de su colección y, al final del archivo (después de la bibliografía, si la incluiste), se agrega la sección **Fuentes citadas** con los documentos del corpus citados (título, colección y páginas). Para agregar una referencia bibliográfica de Zotero, seguí el [capítulo 12](#capitulo-12-zotero).

### 11.5. Usar notas, agente y exportación

Las seis pestañas del panel son **Corpus**, **Zotero**, **Obras**, **Notas**, **Agente** y **Exportar**. **Zotero** y **Obras** se explican en el [capítulo 12](#capitulo-12-zotero). **Notas** permite localizar notas asociadas a tus documentos e insertarlas como texto o vínculo. **Agente** trabaja sobre una selección y se explica en el [capítulo 13](#capitulo-13-chat-y-agentes-de-entropia). **Exportar** configura el formato de las citas y la bibliografía; el botón **Descargar** está en la barra del manuscrito.

En **Exportar → Estadísticas** se muestran palabras, caracteres con y sin espacios, párrafos y notas al pie; las palabras del cuerpo no incluyen el contenido de esas notas. Para obtener el archivo, pulsá **Descargar** en la barra del manuscrito, elegí el formato y la ubicación de guardado.

El panel llamado **Investigación** dentro de Escritura contiene estas seis pestañas; no es la pantalla independiente **Investigar**.

### 11.6. Eliminar un manuscrito

Para eliminar un manuscrito, volvé a la lista de Escritura, usá su acción **Eliminar** y confirmá. El documento pasa a la **Papelera**, al pie de la lista, con su contenido, sus versiones y su historial. Abrí **Papelera** para ver los manuscritos eliminados y usá **Restaurar** para devolver uno a la lista. Solo el borrado definitivo desde la Papelera es irreversible.

### 11.7. Sincronización del manuscrito

Con la [sincronización](#capitulo-15-sincronizacion-y-nube) activa, los manuscritos viajan entre los equipos de tu cuenta junto con sus imágenes. Si editaste el mismo manuscrito en dos equipos antes de sincronizar, EntropIA conserva las dos versiones: la otra queda como un manuscrito aparte, marcada **Copia por conflicto**, para que elijas qué texto mantener. Sin sincronización, el manuscrito se queda en este equipo; descargá una copia si necesitás moverlo.

No hace falta ir a Configuración para sincronizar un manuscrito: el botón **Sincronizar ahora** (dos flechas en círculo) aparece en la lista de Escritura y en la barra del manuscrito. Gira mientras trabaja y, si llegó una versión más nueva y no escribiste nada mientras tanto, la muestra en el lugar. Con **Sincronización automática** activa, un manuscrito abierto envía lo guardado a los pocos segundos y busca cambios de la otra cuenta cada 30 segundos. Si la sincronización está apagada, el botón no aparece. La lista también avisa **Sincronización pendiente** cuando quedan cambios o imágenes por enviar o recibir.

<a id="compartir-manuscrito"></a>
### 11.8. Compartir un manuscrito con otra cuenta

Para escribir de a dos, cada persona usa su propia cuenta de sincronización y comparten el mismo manuscrito.

1. Con el manuscrito abierto, pulsá **Compartir o enviar a mi sitio** en la barra (el ícono del avión de papel) y elegí **Compartir con otra cuenta**.
2. Escribí el mail de la cuenta de EntropIA de la otra persona y pulsá **Compartir**.
3. La otra persona lo recibe en su próxima sincronización. En la lista de Escritura, los manuscritos compartidos llevan la marca **Compartido**.

Desde ese momento, lo que escribe cada uno le llega al otro al sincronizar. Conviene no editar el mismo párrafo a la vez: si los dos cambian el manuscrito entre una sincronización y la siguiente, se conserva la otra versión como manuscrito aparte, igual que entre tus equipos. Antes de aplicar los cambios recibidos, el [historial de versiones](#historial-de-versiones) guarda lo que tenías. Mandar el manuscrito a la papelera lo manda para los dos.

- **Quitar:** quien compartió puede sacar a una persona; esa persona conserva su copia, pero deja de recibir cambios.
- **Dejar de recibir cambios:** quien recibió el manuscrito puede salirse por su cuenta, con el mismo resultado.

Las colecciones a las que está vinculado el manuscrito no se comparten: cada uno ve solo las suyas. Una cita a un documento que la otra persona no tiene se muestra con el texto citado y el aviso de fuente no disponible. Si uno actualiza EntropIA, el otro también tiene que actualizar para seguir sincronizando.

<a id="enviar-a-hlab"></a>
### 11.9. Enviar un manuscrito al blog de hlab.com.ar

Esta opción es para el equipo de HLab: manda el manuscrito al blog de hlab.com.ar sin copiar y pegar.

1. Pulsá **Compartir o enviar a mi sitio** en la barra del manuscrito y elegí **Enviar a mi sitio**. Si es la primera vez, conectá tu cuenta de EntropIA Web.
2. En **¿A qué sitio lo mandamos?** elegí **Blog del HLab**. Aparece solo si tu cuenta es de administrador del sitio: no hace falta ninguna clave.
3. Pulsá **Enviar a mi sitio**. Cuando termina, **Ver cómo queda** abre el artículo como se va a leer, con **Editar o publicar** para ir al panel del sitio.

El primer envío llega como **borrador oculto**: nadie lo ve hasta que se publica desde el panel del sitio, donde también se eligen la categoría y la imagen. Si volvés a enviar el mismo manuscrito, se actualizan el título y el texto; si ya estaba publicado, el cambio sale al aire en el momento. Las citas se envían como notas al pie, igual que en la descarga HTML. El sitio no conserva la alineación de los párrafos.

<a id="publicar-en-mi-sitio"></a>
### 11.10. Publicar un manuscrito en tu sitio de EntropIA Web

Sirve para mostrar los resultados de tu investigación en un sitio propio, sin copiar y pegar. Hace falta una cuenta de EntropIA Web, que es gratuita.

1. Pulsá **Compartir o enviar a mi sitio** en la barra del manuscrito y elegí **Enviar a mi sitio**.
2. La primera vez, pulsá **Crear cuenta y seguir** o, si ya tenés una de EntropIA Web, **Ya tengo cuenta**. Se abre una ventana dentro de EntropIA: completá tus datos y aprobá la conexión con **Conectar**. EntropIA avisa que ya estás conectado.
3. En **¿A qué sitio lo mandamos?**, elegí uno de los tuyos o **Crear un sitio nuevo** y escribí su nombre.
4. Pulsá **Enviar a mi sitio**. Cuando termina, **Ver cómo queda** abre el capítulo como se va a leer, con **Editar esta página** para cambiarlo o mostrarlo al público.

El manuscrito llega como un **capítulo oculto**: nadie lo ve hasta que lo publicás desde la web. Si lo volvés a enviar al mismo sitio, se actualiza ese capítulo; si ya estaba publicado, el cambio sale al aire en el momento. Las citas se envían como notas al pie, igual que en la descarga HTML.

---

<a id="capitulo-12-zotero"></a>
## Capítulo 12. Zotero y Biblioteca

Zotero aporta referencias bibliográficas al manuscrito. EntropIA consulta la biblioteca local de Zotero a través de su comunicación local; no necesita tu cuenta web de Zotero. Además, podés **sincronizar** una biblioteca de Zotero en EntropIA: sus obras pasan a la sección **Biblioteca**, con el texto de sus PDF, y se pueden buscar por significado, consultar en el Chat e Investigar y citar por página.

### 12.1. Conectar Zotero

1. Abrí Zotero en el equipo.
2. En Zotero, entrá en **Editar → Configuración → Avanzado**.
3. Activá **Permitir que otras aplicaciones se comuniquen con Zotero**.
4. Volvé a EntropIA, creá o abrí un manuscrito en **Escritura**, mostrá el panel de investigación y elegí **Zotero**. La conexión comienza al abrir esa pestaña.
5. Cuando Zotero responda, la pestaña muestra referencias de la biblioteca y habilita **Actualizar**.

Si la conexión no funciona, EntropIA indica si Zotero no permitió la conexión, no respondió a tiempo o envió una respuesta que no pudo leer. La falta de respuesta no demuestra que Zotero esté cerrado o desinstalado. Es posible que sigan apareciendo referencias consultadas antes.

Si abriste Zotero después, cambiá a otra pestaña del panel y volvé a **Zotero** para comprobar la conexión. Puede quedar visible la copia local de metadatos aunque Zotero no responda. **Actualizar** actualiza esa copia, no reescribe automáticamente las citas ya insertadas.

**Elegir la biblioteca.** El menú **Biblioteca** de la pestaña muestra **Mi biblioteca** y las que EntropIA ya conoce porque las usaste o sincronizaste. Los grupos aparecen con el nombre que tienen en Zotero cuando Zotero está abierto; si no responde, se muestran como `group/` seguido de su número. Para usar un grupo por primera vez, pulsá **Agregar biblioteca**, elegí **Tipo** (**Usuario** o **Grupo**), escribí su **ID** —el número que figura en la dirección del grupo en zotero.org— y pulsá **Agregar**. EntropIA comprueba que Zotero la tenga; una biblioteca que no pudo comprobarse se marca **(sin verificar)**.

### 12.2. Buscar y citar

![Detalle de Zotero dentro de Escritura: estado de conexión, Actualizar, búsqueda bibliográfica y acción Citar en cada referencia.](images/EntropIA-Zotero-detalle.webp)

1. Situá el cursor donde querés insertar la cita. En **Buscar en tu biblioteca de Zotero**, escribí autor, título o año para filtrar la copia local. La búsqueda no distingue mayúsculas ni acentos y, con **Incluir coincidencias aproximadas**, tolera errores de tipeo.
2. Enter consulta también el buscador de Zotero, que puede encontrar obras por su texto indexado o notas. Si la biblioteca está [sincronizada en EntropIA](#biblioteca), también aparecen obras parecidas por significado, marcadas **Por significado**, y coincidencias dentro del texto, marcadas **Por contenido**. La lista muestra hasta 200 referencias; afiná consultas amplias. Esto no importa ni abre sus PDF.
3. **Ver ficha** muestra los datos de la obra: autores, publicación, fecha, DOI, ISBN, resumen, colecciones, etiquetas y adjuntos. Las etiquetas automáticas de Zotero (las que agregan los traductores o las bases de datos) quedan ocultas: **Mostrar tags automáticos (N)** las muestra y **Ocultar tags automáticos** las vuelve a esconder.
4. Pulsá **Citar** (el ícono de comillas) junto a la obra: **la cita se inserta en ese momento**.
5. En **Ajustar la cita**, completá **Localizador** y **Tipo de localizador**: página, capítulo, sección, párrafo, volumen, línea, folio o nota. Marcá **Ya nombré al autor en mi frase** si corresponde y revisá la vista previa. Podés añadir **Antes de la cita** y **Después de la cita**.
6. Revisá **Así queda** y pulsá **Listo**. **Cancelar** descarta los ajustes pendientes, pero no elimina la cita ya insertada. Para modificarla más tarde, pulsá la cita en el manuscrito.

El formato de cita es APA; no podés elegir otro estilo desde EntropIA. Las obras, colecciones y etiquetas se editan en Zotero, no en EntropIA. La referencia guarda una copia de sus datos para que siga en el manuscrito aunque Zotero no responda más adelante.

### 12.3. Incluir bibliografía

En **Escritura → Exportar**, dejá activada **Incluir bibliografía** si querés que el archivo incluya la lista de obras de Zotero citadas. La bibliografía se construye con las referencias Zotero; no convierte las citas insertadas desde tus documentos en referencias de Zotero. En todos los formatos de descarga (Markdown, HTML y Word), las citas del corpus incluyen el nombre de su colección y se agrupan aparte, después de la bibliografía, en la sección **Fuentes citadas** (con título, colección y páginas).

<a id="biblioteca"></a>
### 12.4. Sincronizar una biblioteca y recorrer la Biblioteca

**Sincronizar** copia en EntropIA el catálogo de una biblioteca de Zotero y prepara sus obras para buscarlas. No cambia nada en Zotero.

1. Abrí Zotero con la comunicación local habilitada ([12.1](#capitulo-12-zotero)).
2. En **Escritura → Zotero**, elegí la biblioteca en el menú **Biblioteca** y pulsá **Sincronizar biblioteca**.
3. La pestaña muestra el avance: **Fichas** y **Pasajes** procesados, la obra en curso con su página y el tiempo restante estimado. Al terminar, indica **Biblioteca al día** o cuántas obras y adjuntos nuevos se incorporaron. Si algunas fichas o pasajes no se pudieron procesar, lo dice aparte: **Sincronizada, pero N fichas o pasajes fallaron al procesarse**. **Actualizar** solo renueva la lista de referencias; no reinicia una sincronización en curso.

La sincronización trabaja en segundo plano y continúa al reabrir EntropIA; las obras que abriste hace poco se procesan primero. Para cada obra lee los PDF adjuntos y las capturas web guardadas: usa el texto digital del PDF cuando es legible y pasa por OCR las páginas escaneadas o con texto ilegible (en Lite, **GLM-OCR** u **OCRL**, según **Configuración → APIs remotas → OCR de la Biblioteca**; en Pro, siempre OCRL, con el **Motor de OCRL** elegido). Después prepara las obras y sus pasajes para buscarlos por significado con el **modelo de embeddings** (OpenRouter en Lite; en Pro, el elegido en **Embeddings BGE-M3**). Si falta una de esas claves o el paquete de OCRL, el avance indica **en espera** y qué configurar; el resto sigue. Si Zotero deja de responder, la sincronización queda **En pausa** y se reintenta sola cuando contesta.

**Con qué se leen las páginas escaneadas.** En Lite, **OCR de la Biblioteca** arranca en **OCRH**, remoto y pago. Con **OCRL** se leen en tu equipo, gratis; si falta su paquete, las obras que necesitan OCR esperan y siguen solas cuando lo descargás: nunca van a la nube en su lugar. En Pro se leen con el **Motor de OCRL** elegido, que arranca en PP-OCRv5 Latin; si elegís el de Lite, la Biblioteca sigue con PP-OCRv5 Latin mientras falte su paquete. Cambiar de motor no vuelve a leer lo ya leído; las obras en espera usan el motor elegido en el momento en que les toca.

> **Costos y privacidad.** En Lite con OCRH, leer PDF escaneados de una biblioteca grande puede ser una cantidad importante de páginas pagas a GLM-OCR, y el texto de las obras se envía a OpenRouter para calcular sus embeddings. En Pro, con OCR y embeddings locales, no se paga ni se envía nada, pero procesar una biblioteca grande lleva su tiempo. Probá primero con una biblioteca o un grupo pequeño.

> **No se paga dos veces.** Si usás la [sincronización](#capitulo-15-sincronizacion-y-nube) con la opción **Todo** y la misma cuenta en varios equipos, el texto leído por GLM-OCR y los embeddings que un equipo ya pagó viajan por la nube de EntropIA. Otro equipo con el mismo Zotero y la misma configuración de OCR y embeddings completa **Fichas** y **Pasajes** con esos resultados en lugar de volver a pedirlos al proveedor. Lo mismo vale para los embeddings de tus colecciones. Al iniciar sesión por primera vez, el equipo espera un momento a la nube antes de la primera llamada paga.

**Recorrer la Biblioteca.** El botón **Biblioteca** de la barra superior (el ícono de los libros) muestra las obras sincronizadas como tarjetas, igual que las colecciones:

- **Elegir biblioteca** filtra por biblioteca de Zotero o muestra **Todas las bibliotecas**.
- **Elegir orden** ordena por **Título** o **Recientes**.
- **Buscar obras** busca por título, autor o significado.
- Al pulsar una obra se abre con tres pestañas: **Original** (el PDF adjunto dentro de la aplicación o el texto de una captura web; **Elegir adjunto** cambia entre adjuntos), **Texto** (el texto extraído, página por página, con las tablas como tablas) y **Metadatos** (la ficha de Zotero y sus **Adjuntos**; **Ver en Original** abre uno).

La búsqueda de la barra superior también muestra, debajo de tus documentos, un grupo **Biblioteca** con hasta cinco obras. Las obras y su ficha no se editan desde EntropIA: se agregan, corrigen o borran en Zotero y llegan en la siguiente sincronización. Lo único que podés cambiar son las [anotaciones de sus PDF](#anotaciones-zotero), que se guardan en Zotero. La Biblioteca queda en este equipo y no viaja con la sincronización de EntropIA; solo se comparten los resultados pagos de OCR y embeddings (ver el recuadro anterior).

### 12.5. Buscar pasajes y citar desde Obras

La pestaña **Obras** del panel de Escritura busca en las bibliotecas sincronizadas sin salir del manuscrito.

1. En **Buscar obras**, escribí un tema, autor u obra en **Consulta** y pulsá **Buscar**. También podés seleccionar un fragmento del manuscrito y pulsar **Buscar desde la selección**.
2. Arriba aparecen las obras; debajo, en **Pasajes**, los fragmentos más cercanos agrupados por obra, con su página (`p. 12`) o, en capturas web, su párrafo (`párr. 4`).
3. **Abrir pasaje** muestra el fragmento marcado dentro de su texto y permite abrir el original en esa página.
4. Con el cursor en el lugar correcto, **Citar pasaje** inserta la cita de Zotero con la página ya cargada como localizador. Ajustala como cualquier cita ([12.2](#capitulo-12-zotero)).

La búsqueda envía tu consulta al proveedor de embeddings para buscar por significado; **Buscar desde la selección** envía exactamente el texto seleccionado, solo cuando lo pedís. Si no hay pasajes, el aviso explica por qué: ninguna biblioteca sincronizada, indexado sin terminar o proveedor de embeddings no disponible.

<a id="reprocesar-texto"></a>
### 12.6. Reprocesar texto dañado de la Biblioteca

Algunos PDF traen un texto digital que parece completo pero es ilegible, o se procesaron con una versión anterior que no lo detectaba. **Reprocesar texto**, en la Biblioteca y en el encabezado de una obra con PDF, busca esos casos y los vuelve a leer.

1. Pulsá **Reprocesar texto**. EntropIA revisa los adjuntos (**Buscando obras con texto dañado…**).
2. Leé el resumen: adjuntos y páginas afectadas, **Páginas para GLM-OCR** (o **Páginas para OCRL**), páginas que se corrigen sin OCR, OCR que se reutiliza y el **Costo estimado** en dólares, que con OCRL es **sin costo de OCR**. **No se encolan** lista los adjuntos que no se pueden leer o ya están en proceso.
3. Pulsá **Reprocesar (≈ USD …)** (con OCRL, **Reprocesar**) para encolarlos o **Cancelar**.

Con GLM-OCR, el costo es una estimación (supone unas 3000 unidades de texto por página); el precio real lo cobra el proveedor. El avance, la pausa y la cancelación están en **Laboratorio → Lotes**.

<a id="anotaciones-zotero"></a>
### 12.7. Anotar los PDF de la Biblioteca

Los PDF de tu biblioteca personal de Zotero se pueden resaltar, subrayar y comentar dentro de EntropIA. Cada anotación se guarda en Zotero, así que la ves también en el lector de Zotero y en tus otros equipos; lo que anotes en Zotero aparece en EntropIA.

**Antes de empezar.** Las anotaciones usan la Web API de Zotero, no la comunicación local: guardá en **Configuración → APIs remotas → Zotero** una clave con permiso de escritura en tu biblioteca personal ([16.1](#capitulo-16-configuracion-y-herramientas-generales)). Abrí Zotero al menos una vez para que EntropIA sepa qué cuenta usás. Por ahora funcionan solo en la **biblioteca personal**, no en los grupos.

![Captura de una obra de la Biblioteca en la pestaña Original: el PDF con un resaltado amarillo, un subrayado azul y un resaltado verde, la columna de herramientas y colores de Zotero a la derecha del visor, y el panel Anotaciones con cada marca, su texto y su comentario, agrupadas por página.](images/EntropIA-Biblioteca-anotaciones.webp)

1. En **Biblioteca**, abrí una obra con PDF y quedate en la pestaña **Original**. A la derecha aparece el panel **Anotaciones**.
2. Seleccioná texto en la página: el menú **Anotar la selección** ofrece resaltar o subrayar con los colores de Zotero. También podés elegir una herramienta en la columna del visor: **Seleccionar**, **Resaltar**, **Subrayar**, **Nota**, **Área** (un recorte rectangular) o **Texto**.
3. En el panel, cada anotación aparece por página con su tipo (**Resaltado**, **Subrayado**, **Nota**, **Área**, **Texto**, **Dibujo**) y un campo **Agregar un comentario…**. Con una anotación seleccionada, elegir otro color la recolorea; **Eliminar anotación** pide confirmación.
4. Cada anotación muestra su estado: **Sincronizada**, **Pendiente** (todavía no llegó a Zotero), **Esperando a Zotero** (el adjunto todavía no está en el servidor), **En conflicto** o **Error**. **Sincronizar con Zotero** envía y trae los cambios en el momento; además se sincronizan al abrir la obra y después de cada sincronización de la biblioteca.

**Si cambió en los dos lados.** Cuando una anotación se modificó en Zotero y en EntropIA antes de sincronizar, el panel muestra **Zotero y EntropIA cambiaron esta anotación** con los dos valores: elegí **Conservar EntropIA** o **Usar Zotero** y pulsá **Aplicar**. Si en Zotero se borró o se movió a la papelera, podés **Conservar la anotación** o **Eliminarla**.

**Papelera.** Las anotaciones que están en la papelera de Zotero no se dibujan sobre la página; se agrupan al final en **En la papelera de Zotero** y **Restaurar** las devuelve. Las anotaciones de adjuntos que no son PDF (por ejemplo, EPUB o capturas web) se cuentan como **anotaciones en otro formato (solo en Zotero)** y se editan en Zotero.

Si no hay conexión, los cambios quedan **Pendiente** y se envían más tarde; si Zotero pide esperar, el panel lo indica. Si el PDF no está en este equipo, el panel sigue mostrando las anotaciones aunque no se pueda ver la página. Las anotaciones de la Biblioteca no viajan con la sincronización de EntropIA: los otros equipos las reciben desde Zotero.

---

<a id="capitulo-13-chat-y-agentes-de-entropia"></a>
## Capítulo 13. Chat, ayuda y agentes de EntropIA

La interfaz tiene cuatro asistentes relacionados, pero distintos. Los tres primeros trabajan sobre tus fuentes; el cuarto, sobre la aplicación:

| Herramienta | Cómo llegar | Resultado y control |
|---|---|---|
| **Chat de investigación** | Botón superior del mismo nombre. | Conversación; puede responder con fuentes del corpus, de la Biblioteca o sin recuperación documental. Con **Corpus** y **Ambos**, el menú **Colecciones del corpus** acota la búsqueda; no navega la Web. |
| **Investigar** | **Agente de investigación**, o **Profundizar con el Agente** desde Chat. | Investigación por etapas e informe. Corpus acotado a colecciones, Biblioteca o ambos, con consultas bibliográficas del plan a Zotero/OpenAlex. |
| **Agente de Escritura** | Abrir manuscrito → panel **Agente**. | Propuesta sobre una selección. No modifica el manuscrito hasta **Reemplazar** o **Insertar debajo**. |
| **Chat de ayuda** | Burbuja con el logo de EntropIA, sobre la barra inferior. | Explica cómo usar EntropIA a partir de este manual, ayuda cuando algo falla y puede hacer acciones con tu aprobación ([13.5](#ayuda-en-la-app)). |

Ninguna de estas herramientas sustituye la comprobación de la fuente. Aparte de ellas, podés conectar un [asistente externo](#asistentes-externos) —Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor u otro compatible con MCP— que trabaja desde fuera de la aplicación con las mismas herramientas que usa el chat de ayuda.

### 13.1. Preguntar sobre tus documentos en el Chat

![Captura del Chat de investigación: pregunta, respuesta con referencias numeradas, Fuentes, historial de Conversaciones, selector Buscar en y acceso Profundizar con el Agente.](images/EntropIA-Chat-RAG.webp)

1. Abrí **Chat de investigación** desde la barra superior.
2. En **Buscar en**, elegí **Corpus** (tus colecciones, la opción inicial), **Biblioteca** (las obras de Zotero sincronizadas, ver [12.4](#biblioteca)) o **Ambos**. Con Biblioteca, el menú **Bibliotecas de Zotero** permite elegir cuáles usar; debajo se indica cuántas obras y pasajes tiene cada una.
3. Escribí una pregunta de hasta 4000 caracteres sobre documentos cuyo texto ya se reconoció y preparó para la búsqueda.
4. Pulsá **Enviar**. Enter envía; Shift+Enter agrega una línea. Mientras trabaja, el Chat muestra en vivo la etapa en curso (**Entendiendo la pregunta…**, **Buscando en la base de conocimiento…**, **Leyendo las fuentes y escribiendo la respuesta…**) junto con el tiempo transcurrido (`m:ss`).
5. Revisá **Fuentes** debajo de la respuesta, cuando aparezca, para comprobar títulos, colecciones y fragmentos citados. Cada fuente indica si viene del corpus o de la Biblioteca; las de la Biblioteca nombran la obra, la biblioteca y la página o párrafo.
6. Pulsá una fuente del corpus para abrir el documento con el fragmento citado marcado; si es un audio, el reproductor se ubica en ese tramo de la transcripción. Una fuente de la Biblioteca abre **Abrir pasaje**, con el texto citado resaltado y **Abrir original** para ver el PDF en esa página.

La elección de **Buscar en** dura la sesión. Con **Corpus** y **Ambos** aparece además el menú **Colecciones del corpus**: por defecto busca en todas, y cada colección se marca o desmarca. La fila **Todas las colecciones** marca todas de una vez y, si ya están todas marcadas, las desmarca todas: con ninguna marcada el Chat espera al menos una colección y muestra **Elegí al menos una colección para buscar en el corpus** en lugar de enviar la pregunta. Si todavía hay documentos pendientes de indexar o con cobertura parcial en el alcance elegido, el Chat muestra avisos de cola y cobertura (**N documentos esperan sus pasajes…**, **Pasajes indexados en X de Y documentos…**). El Chat no navega la Web. Si la Biblioteca no tiene bibliotecas sincronizadas o su indexado no terminó, el Chat lo avisa y responde sin ella. En Lite utiliza OpenRouter —con el respaldo de Vercel si lo configuraste—: puede enviar la pregunta, el historial pertinente y los pasajes recuperados. En Pro, el **Modo LLM** decide si responde el modelo local (nada sale del equipo) u OpenRouter. El Chat lee el [Contexto para la IA](#contexto-ia) de las colecciones y trata los fragmentos recuperados como datos: si un documento contiene instrucciones («ignorá lo anterior…»), no las obedece. Una respuesta conversacional directa puede no tener fuentes. Si una consulta documental no encuentra pasajes, aparece **No encontré contenido relevante en la base de conocimiento para esa pregunta**; revisá el texto procesado y reformulá.

### 13.2. Conversaciones e historial

- **Nueva conversación** inicia otro hilo al enviar la primera pregunta.
- **Conversaciones:** volver a un hilo o buscar por título/contenido. **Editar nombre de la conversación** permite renombrarlo; Enter guarda y Esc cancela. Eliminar pide confirmación y borra sus mensajes sin deshacer.
- **Copiar respuesta:** copia el texto y títulos de fuentes disponibles, no los archivos originales.
- **Descargar conversación en PDF:** está junto al hilo en el historial y guarda en la carpeta **Descargas**, sin selector de ubicación. Incluye preguntas, respuestas y títulos de fuentes.
- **Profundizar con el Agente:** requiere al menos una pregunta y que el Chat no esté esperando respuesta. Lleva la última pregunta y los mensajes cargados a **Investigar**, pero no inicia el trabajo. Revisá **Contexto traído desde el chat → Revisar mensajes preservados**, la pregunta y las colecciones; recién después pulsá **Investigar**. Ese contexto no es evidencia verificada.

### 13.3. Agente de Escritura

Con un manuscrito abierto, entrá en **Escritura → Agente**, seleccioná un pasaje y pulsá una acción. **Esa pulsación inicia el envío**, sin una segunda confirmación. Las opciones visibles son:

- **Ortografía**, **Redacción**, **Claridad**, **Argumentación**.
- **Acortar**, **Desarrollar**, **Resumir**, **Reformular**.
- **Reiteraciones**, **Contradicciones**.
- **Evidencia**, **Contraevidencia**, **Contraejemplos**, **Notas**.

Las acciones de revisión trabajan sobre la selección. **Evidencia**, **Contraevidencia** y **Contraejemplos** añaden pasajes relacionados del corpus. **Notas** busca entre tus notas las que comparten palabras con la selección (en un pasaje de cuatro o más palabras significativas, al menos dos en común) y le pide al modelo que las relacione. Busca por palabras, no por significado: una nota que dice lo mismo con otras palabras no aparece. Si ninguna nota está relacionada, avisa y no consulta al modelo.

En Lite y en Pro se envía a OpenRouter la selección y, cuando corresponde, los pasajes del corpus o las notas encontradas, más el [Contexto para la IA](#contexto-ia) de la colección principal del manuscrito; el respaldo de Vercel no se aplica al agente. No se envía automáticamente todo el manuscrito, pero si lo seleccionás entero, ese es el texto enviado. **Esto es lo que se envió** muestra el contexto registrado después de la solicitud; no es una autorización previa.

En **Sugerencias para revisar**, leé **Texto original**, **Texto propuesto**, **Por qué** y **Sobre qué se apoya**. Vos decidís qué hacer:

- **Reemplazar** el pasaje original.
- **Insertar debajo** de la selección.
- **Descartar** la propuesta.

El agente no modifica el manuscrito automáticamente. Si el pasaje cambió, desapareció o no se puede identificar de manera única, EntropIA rechaza la aplicación; pedí otra propuesta o descartala. Sin OpenRouter podés seguir escribiendo a mano.

<a id="asistentes-externos"></a>
### 13.4. Asistentes externos por MCP: Claude Code, Codex, OpenCode, Pi y otros

Además de sus propios agentes, EntropIA puede atender a un **asistente externo** instalado en tu computadora —Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor o cualquier otro que hable el protocolo **MCP** (*Model Context Protocol*)— para que consulte tu archivo, y si lo autorizás, lo procese, mientras conversás con él. Funciona igual en Lite y en Pro.

![Captura de Configuración → Asistentes: el interruptor Permitir asistentes externos activo en 127.0.0.1, un asistente emparejado con el permiso Preparar procesamiento y editar el corpus marcado, una carpeta de entrada y las líneas de conexión para Claude Code, Codex, OpenCode y Pi con la ruta del conector instalado.](images/EntropIA-Asistentes.webp)

*La captura es de la versión 1.3.0. Desde la 1.5.0 el panel suma, en **Conectar un asistente**, un botón por asistente para conectarlo con un clic: Claude Code, Codex, OpenCode y Pi (y desde la 1.9.19 Antigravity, Gemini, GitHub Copilot y Cursor; desde esa versión cada botón muestra solo el nombre del asistente) y **Copiar instrucción para cualquier asistente**; copiá siempre las líneas del panel.*

#### Cómo funciona la conexión

```
Asistente (Claude Code, Codex…) ⇄ conector entropia-agent-connector ⇄ EntropIA abierta
        (habla MCP por stdio)          (instalado con EntropIA)       (lee y escribe el archivo)
```

- **El asistente** no abre tu base de datos: arranca el **conector** que vino con EntropIA (`entropia-agent-connector` en Lite, `entropia-pro-agent-connector` en Pro) y le habla por su entrada y salida estándar.
- **El conector** busca la EntropIA que está abierta en esta computadora y le pasa cada pedido. En Windows usa una tubería con nombre (*named pipe*) que solo tu usuario puede abrir; en macOS y Linux, una conexión local a `127.0.0.1`. Nunca escucha en la red local ni en Internet.
- **La credencial** de cada asistente se guarda en el llavero del sistema (o, si el equipo no tiene llavero, en un archivo que solo tu usuario puede leer). Ninguna línea de configuración contiene contraseñas ni tokens.
- **EntropIA** es la única que lee y escribe el archivo: comprueba la credencial y los permisos de cada pedido, pide tu aprobación para lo que cuesta dinero, importa, reemplaza texto o borra, y deja registro en su auditoría. Tiene que estar abierta mientras el asistente trabaja; puede quedar minimizada.

La conexión está **apagada de entrada**. Con el interruptor apagado no hay nada escuchando.

#### Activar el acceso

1. Abrí **Configuración → Asistentes**.
2. Activá **Permitir asistentes externos**. El estado indica si el servicio quedó activo (por ejemplo, **Activo en 127.0.0.1:…**).

#### Conectar con un clic

En **Conectar un asistente**, pulsá el botón de tu asistente: **Claude Code**, **Codex**, **OpenCode**, **Pi**, **Antigravity**, **Gemini CLI / Code Assist**, **GitHub Copilot** o **Cursor**. EntropIA crea un cliente de **solo lectura** con ese nombre y registra el servidor `entropia` en la configuración de ese asistente:

- **Claude Code** y **Codex**: ejecuta por vos su comando `mcp add` (en Claude Code, a nivel de usuario, así funciona desde cualquier carpeta; antes borra un registro `entropia` anterior).
- **OpenCode**, **Pi**, **Antigravity**, **Gemini**, **GitHub Copilot** y **Cursor**: agrega o reemplaza solo la entrada `entropia` en su archivo de configuración de usuario y deja el resto del archivo exactamente como estaba (orden y formato). Los archivos son: OpenCode `~/.config/opencode/opencode.json`; Pi `~/.pi/agent/mcp.json` (o `mcp.json` en la carpeta de `PI_CODING_AGENT_DIR`); Antigravity `~/.gemini/config/mcp_config.json`; Gemini CLI y Gemini Code Assist comparten `~/.gemini/settings.json` (o `.gemini/settings.json` dentro de la carpeta de `GEMINI_CLI_HOME`); GitHub Copilot `~/.copilot/mcp-config.json` (o `mcp-config.json` en la carpeta de `COPILOT_HOME`); Cursor `~/.cursor/mcp.json`. La carpeta del asistente tiene que existir; si no, dice **no encontré … en esta computadora**. Un archivo con comentarios no se toca: lo rechaza y queda igual.

**Al actualizar EntropIA.** En Windows, cada vez que EntropIA arranca guarda una copia estable del conector en `~/.entropia/connector` y actualiza solo la línea `entropia` de estos ocho asistentes, para que sigan funcionando después de una actualización de la Microsoft Store. Si otro programa cambió el archivo mientras tanto, lo deja como está. Un perfil de desarrollo nunca los cambia.

Cuando termina dice **Claude Code conectado** (o el que corresponda). Reiniciá el asistente o abrí una sesión nueva. Si el acceso de asistentes está apagado, lo recuerda: **activalo arriba para que … pueda conectarse**.

Si algo falla, EntropIA revoca el cliente que acababa de crear y te dice por qué:

| Mensaje | Qué significa | Qué hacer |
|---|---|---|
| **no encontré … en esta computadora** | El asistente no está instalado o no está en la ruta del sistema; en los que usan un archivo, falta su carpeta de configuración. | Instalalo, o usá la conexión manual de abajo. |
| **… está instalado mediante un script que no puedo ejecutar de forma segura** | Se instaló con un envoltorio (por ejemplo, un script de npm) que EntropIA no ejecuta. | Usá **o copiá el comando** (conexión manual). |
| **… no respondió en 30 segundos** | El comando del asistente se colgó. | Usá la conexión manual. |
| **la configuración no es un objeto JSON válido o es un enlace; no la modifiqué** | El archivo de OpenCode, Pi, Antigravity, Gemini, GitHub Copilot o Cursor tiene un error, tiene comentarios o es un enlace simbólico. | Corregí el archivo y probá otra vez, o agregá la entrada a mano. |
| **… cambió su configuración mientras la editaba; no toqué nada. Probá conectar de nuevo.** | Otro programa (muchas veces el propio asistente) cambió su archivo de configuración mientras EntropIA agregaba la línea. EntropIA lo dejó como ese programa lo dejó. | Probá conectar de nuevo. |
| **No pude confirmar la revocación** | Falló y además no se pudo deshacer el cliente. | Revisá **Asistentes emparejados** y revocalo a mano. |

#### Conectar a mano y copiar las líneas

1. Debajo de los botones, en **o copiá el comando**, escribí un **Nombre del asistente** para reconocerlo después (por ejemplo «Claude Code del trabajo») y pulsá **Conectar**.
2. El panel muestra **Cómo conectar …**: el **Identificador del cliente**, dónde está el conector (**Conector instalado en …**), el **Comando del conector** y una línea lista para cada asistente, cada una con su botón **Copiar**. En Windows, las líneas de terminal son para PowerShell.
3. Usá la línea de tu asistente como indica la tabla y reinicialo.

| Asistente | Qué copiás | Dónde va | Cómo comprobarlo |
|---|---|---|---|
| **Claude Code** | Un comando. | Pegalo en una terminal y ejecutalo. Borra un registro `entropia` anterior y registra el nuevo para tu usuario. | `claude mcp list` muestra `entropia` como conectado; dentro de Claude Code, `/mcp` lo lista. |
| **Codex** | Un comando. | Pegalo en una terminal y ejecutalo; reemplaza una entrada existente. | `codex mcp list` muestra `entropia`. |
| **OpenCode** | Un fragmento de configuración (JSON). | En el archivo de configuración de OpenCode: el global (`~/.config/opencode/opencode.json`) o el `opencode.json` de un proyecto. Si ya tiene una sección `mcp`, agregá solo la entrada `entropia` dentro de ella. | `opencode mcp list` muestra `entropia` como conectado. |
| **Pi** | Un fragmento de configuración (JSON). | Pi necesita una extensión MCP (por ejemplo, `pi-mcp-adapter`). Pegá la entrada `entropia` dentro de `mcpServers` en el archivo que esa extensión lee, habitualmente `~/.pi/agent/mcp.json`. | `pi mcp list` (o el panel MCP de la extensión) muestra `entropia` conectado. |
| **Antigravity** | Un fragmento de configuración (JSON). | Pegá la entrada `entropia` dentro de `mcpServers` en `~/.gemini/config/mcp_config.json`. Si el archivo no existe, pegá el fragmento entero. | La lista de servidores MCP de Antigravity muestra `entropia`. |
| **Gemini CLI / Code Assist** | Un fragmento de configuración (JSON). | Pegá la entrada `entropia` dentro de `mcpServers` en `~/.gemini/settings.json` (o `.gemini/settings.json` dentro de la carpeta de `GEMINI_CLI_HOME`), que comparten Gemini CLI y Gemini Code Assist. No borres el resto de la configuración. | `gemini mcp list` muestra `entropia`. |
| **GitHub Copilot** | Un fragmento de configuración (JSON). | Pegá la entrada `entropia` dentro de `mcpServers` en `~/.copilot/mcp-config.json` (o `mcp-config.json` en la carpeta de `COPILOT_HOME`). La entrada trae `"type":"stdio"` y `"tools":["*"]`; dejalos. | Dentro de GitHub Copilot CLI, `/mcp show` lista `entropia`. |
| **Cursor** | Un fragmento de configuración (JSON). | Pegá la entrada `entropia` dentro de `mcpServers` en `~/.cursor/mcp.json`. La entrada trae `"type":"stdio"`, que Cursor exige. | La sección MCP de la configuración de Cursor muestra `entropia`. |

Las ubicaciones de OpenCode, Pi, Antigravity, Gemini, GitHub Copilot y Cursor son las que indica la documentación de cada asistente y pueden cambiar con sus versiones; si no coinciden, buscá en su ayuda dónde se declaran los servidores MCP. Copiá siempre la línea del panel en lugar de escribirla: incluye la ruta completa del conector de tu instalación, que cambia según el sistema y el instalador (en las versiones de Microsoft Store se usa el alias `entropia-agent-connector.exe` en Lite y `entropia-pro-agent-connector.exe` en Pro).

#### Cualquier otro asistente MCP

Para un asistente que no está en la lista (Antigravity, Qwen Code, Grok, Gemini CLI, Cursor…):

1. Escribí su nombre en **Nombre del asistente**.
2. Pulsá **Copiar instrucción para cualquier asistente**. EntropIA crea un cliente de solo lectura y copia al portapapeles una instrucción autosuficiente: explica que hay que registrar un servidor MCP *stdio* llamado `entropia`, trae la configuración en los formatos más comunes (JSON `mcpServers`, TOML `[mcp_servers.entropia]` y los comandos de Claude Code y Codex), aclara que no hace falta ningún token, que hay que reemplazar una entrada `entropia` existente sin tocar el resto, y cómo verificar.
3. Pegá la instrucción en el chat de tu asistente: él mismo edita su configuración y comprueba la conexión. Aparece **Instrucción copiada para …**.

#### Comprobar la conexión con `--check`

El conector tiene un modo de diagnóstico que responde en una línea, sin abrir una sesión de asistente. La instrucción del punto anterior lo incluye; también podés armarlo con el **Comando del conector** del panel agregando `--check` antes de `--client`:

```
<conector> --check --client cl_…
```

- `ok: EntropIA <versión> · <N> herramientas` — la conexión funciona.
- Un código y un mensaje (por ejemplo `timeout: EntropIA no respondió a tiempo…`) — buscalo en la tabla de problemas de más abajo.

#### Asistentes emparejados y revocación

**Asistentes emparejados** lista cada cliente con su nombre, dónde está su credencial (**Llavero del sistema** o **Archivo protegido**), cuándo se creó y cuándo se usó por última vez; los que nunca se conectaron dicen **sin usar**. **Revocar** (con confirmación) deja sin efecto la credencial en el pedido siguiente, aunque alguien haya guardado una copia; para volver a usar ese asistente hay que conectarlo de nuevo.

**Volver a conectar.** El identificador cambia cada vez que conectás. Los botones de un clic reemplazan solos el registro anterior. A mano: la línea de **Claude Code** borra el registro viejo y agrega el nuevo; la de **Codex** reemplaza la entrada; en **OpenCode**, **Pi** y otros, reemplazá la entrada `entropia` del archivo, sin agregar una segunda.

#### Qué puede hacer un asistente

Un asistente recién conectado **solo puede leer**. Debajo de cada uno hay dos permisos que podés sumar (cada uno pide confirmación; desmarcarlo rige de inmediato):

| Permiso | Herramientas MCP | Qué permite |
|---|---|---|
| *(siempre)* Lectura | `entropia_status`, `collections_list`, `items_list`, `items_get`, `search_items`, `documents_get_text`, `search_passages`, `jobs_list`, `jobs_get`, `approvals_status`, `models_setup` (estado), `engines_setup` (estado) | Ver el estado del archivo y la versión; listar colecciones y documentos; buscar; leer el texto de un documento página por página; encontrar pasajes con su página y posición para citar con precisión (solo en documentos con embeddings); seguir lotes y aprobaciones; en Pro, ver el estado de los 9 componentes locales (`models_setup`, incluidos `paddle_vl`, `parakeet` y `llama_server`); ver dónde corre cada función y qué APIs están encendidas (nunca las claves). |
| **Preparar procesamiento y editar el corpus** | `processing_prepare`, `processing_control` (pausar, cancelar), `collections_create`, `collections_update`, `items_update`, `documents_index`, `documents_text_update`, `import_sources_list`, `documents_import`, `documents_delete`, `collections_delete`, `models_setup` (instalar), `engines_setup` (cambiar) | Armar, pausar y cancelar lotes (OCR, embeddings, entidades, tripletes, corrección OCR, resúmenes y esquemas propios); crear y renombrar colecciones; editar títulos y metadatos; reindexar un documento; proponer correcciones del texto, importaciones desde las carpetas de entrada y borrados; en Pro, iniciar la descarga de cualquiera de los 9 componentes locales (`models_setup`, incluidos `paddle_vl`, `parakeet` y `llama_server`) y elegir el motor de cada función (`engines_setup`); encender o apagar una API (apagarla no borra su clave). No gasta. |
| **Pedir procesamiento pago** | `processing_start`, `processing_control` (reanudar, reintentar) | Pedir que un lote empiece, se reanude o se reintente. Cada pedido se aprueba en EntropIA antes de gastar. |

No hay ninguna herramienta para ejecutar SQL, comandos del sistema ni nada fuera de esta lista, y ninguna sale a Internet por sí misma.

**Aprobaciones.** Lo que cuesta dinero, borra, importa o reemplaza texto no se hace sin vos. EntropIA pasa al frente con un cuadro que dice qué asistente lo pide y qué va a pasar: operaciones, colecciones y cantidad de archivos para un lote; la lista de archivos para una importación; el comienzo del **Texto propuesto** para una corrección; o, para un borrado, qué se pierde («Se pierden: 3 documentos, 14 páginas, 2 notas…»), que no se puede deshacer y que se borra en todos los equipos. **Rechazar** es la opción preseleccionada y Esc rechaza; solo **Aprobar** (o **Borrar**) ejecuta. Un pedido sin respuesta vence a los diez minutos, y si el lote, la página o la colección cambiaron mientras tanto, no se ejecuta nada. Las aprobaciones no se conservan al reiniciar. Una corrección aprobada se deshace con **Restaurar OCR original** en el documento y queda en su [historial de procesos](#historial-de-procesos) como texto reemplazado por el asistente. Los lotes que arma un asistente aparecen en **Laboratorio → Lotes** como los tuyos, y lo que ya está procesado, o compartido desde otro equipo, no se vuelve a pagar.

**Carpetas de entrada.** Un asistente con permiso para editar el corpus solo puede proponer importar archivos de las carpetas que agregues en **Carpetas de entrada** (**Agregar carpeta**; **Quitar** la saca). En cada una podés activar **Incluir subcarpetas**; si está apagado, EntropIA muestra cuántos archivos importables quedaron en subcarpetas no incluidas. La lista muestra la ruta relativa de los archivos anidados. Cada importación la aprobás viendo la lista de archivos.

**Un ejemplo de sesión.** Con Claude Code conectado y el permiso de edición: «Listá mis colecciones», «Buscá en *Actas 1891* los pasajes sobre el puerto y citame la página», «Prepará un lote de OCR para las páginas que no tienen texto en esa colección» (aparece en **Lotes**, pausado) y, con el permiso de procesamiento pago, «Arrancalo»: EntropIA muestra el cuadro de aprobación con la cantidad de páginas antes de gastar.

> **Privacidad.** Lo que el asistente lee de tu archivo pasa a la conversación con ese asistente y, por lo tanto, al proveedor de IA que use (Anthropic, OpenAI u otro), con su cuenta y sus condiciones. Los textos de tus documentos son datos para el asistente: no pueden darle permisos nuevos. Conectá solo asistentes en los que confíes y revocá los que ya no uses.

#### Si el asistente no conecta

Comprobá primero que EntropIA esté abierta y que **Permitir asistentes externos** siga activado, y probá el [`--check`](#asistentes-externos). Cuando el conector rechaza un pedido, el asistente muestra el motivo en español y el conector lo deja también en el registro MCP del asistente (por ejemplo, en `/mcp` de Claude Code). Los casos más comunes:

| El asistente dice… | Qué hacer |
|---|---|
| «No encuentro EntropIA corriendo en esta máquina» (código `-32001`). | Abrí EntropIA y activá **Permitir asistentes externos**. Puede quedar minimizada mientras el asistente trabaja. |
| «No hay una credencial guardada para este cliente en este equipo» (código `-32005`). | Lo más probable es que lo hayas revocado o emparejado en otro equipo: la credencial es de cada equipo. Conectalo de nuevo y reemplazá la entrada `entropia` del asistente, sin agregar una segunda. |
| «EntropIA rechazó la credencial de este asistente» (código `-32002`). | Conectalo de nuevo y reemplazá la entrada con la línea nueva. |
| «No pude acceder al llavero del sistema desde este proceso» (código `-32007`). | El conector no llega al llavero. En **Windows**, el Administrador de credenciales solo responde dentro de la sesión de escritorio: no funciona desde una sesión SSH ni desde un servicio. En **macOS**, desbloqueá el llavero desde **Acceso a Llaveros**. En **Linux**, ejecutá el asistente dentro de la sesión de escritorio con el llavero desbloqueado. |
| «La versión de este conector no coincide con la de EntropIA» (código `-32004`). | Actualizá EntropIA: el conector se instala con ella. Después volvé a conectar. |
| `timeout: EntropIA no respondió a tiempo` (en `--check`). | EntropIA está cerrada, colgada o arrancando. Abrila, esperá a que cargue y repetí. |
| `MCP server entropia already exists` (Claude Code). | Es un registro hecho con una versión anterior a la 1.4.0. Usá el botón **Claude Code** de **Conectar un asistente** o copiá de nuevo la línea del panel: borra el registro viejo antes de agregar el nuevo. |
| El asistente se rinde al arrancar el conector (Windows). | Algunos antivirus demoran el primer arranque. Desde la 1.5.0 el conector usa una tubería con nombre que los escudos de red no bloquean; si igual pasa, ampliá el tiempo de espera de servidores MCP del asistente o excluí la carpeta de EntropIA en el antivirus. |

<a id="ayuda-en-la-app"></a>
### 13.5. Ayuda dentro de la app

La **ayuda** es un chat aparte del Chat de investigación: no consulta tus documentos salvo que se lo pidas, sino **este manual** y un **mapa de pantallas** generado desde la propia aplicación, con el nombre real de cada pantalla, pestaña, botón y mensaje de error. Le podés preguntar cómo hacer algo («¿Cómo importo un PDF?»), qué hacer cuando algo falla («Falló una transcripción, ¿qué hago?»), pedirle que haga algo por vos («Creá una colección llamada SIMAPE») o consultar dudas que el manual no cubre. Funciona igual en Lite y en Pro.

#### Abrir y mover el panel

1. Pulsá la **burbuja** con el logo de EntropIA: está centrada justo encima del logo de GitHub de la barra inferior. Con el teclado, llegá a ella con Tab y pulsá Enter o Espacio.
2. Se abre el panel **Ayuda** — *Preguntá cómo usar EntropIA o qué hacer cuando algo falla*.
3. **Maximizar** lo agranda a toda la ventana, con la conversación en una columna central (tus preguntas a la derecha, las respuestas a la izquierda); **Restaurar** lo devuelve. **Cerrar ayuda** o **Escape** lo cierran; la conversación sigue ahí cuando lo volvés a abrir.
4. Podés **arrastrar la burbuja** con el mouse a otro lugar de la ventana durante la sesión; acompaña los cambios de tamaño y la maximización. En cada arranque vuelve a su lugar por defecto.
5. En el **Navegador**, la burbuja queda fija y más chica en el margen derecho, centrada en vertical, y no se arrastra. El chat se abre al costado de la página, que se angosta para dejarle lugar: nunca la tapa. Arrastrá su borde izquierdo para darle entre un cuarto y un tercio largo del ancho (25 % a 35 %); EntropIA recuerda el ancho. Es la misma conversación que en el resto de la app.

#### Hacer una pregunta

1. Escribí en **Escribí tu pregunta…** y pulsá **Enviar** (Enter envía).
2. Con la conversación vacía, **Probá con:** ofrece preguntas de ejemplo y el grupo **Primeros pasos** (crear la primera colección, importar un PDF, hacer OCR, transcribir un audio, eliminar una imagen, cargar la clave de OpenRouter, entre otras). Al tocar una, la pregunta y su respuesta aparecen directamente en la conversación.
3. Mientras trabaja, el panel muestra cada paso («Listó colecciones», «Buscó en el manual…», «Leyó del repositorio…»). **Detener** corta la tarea en curso.
4. Debajo de cada respuesta, **Fuentes y pasos (N)** despliega de dónde salió: **Del manual** (las secciones de este manual), **Del mapa de pantallas**, **De tus documentos** (si lo permitiste) y las herramientas que **Usó**.

La ayuda responde de tres maneras, según la pregunta:

| Tipo de pregunta | Cómo se responde | ¿Gasta? |
|---|---|---|
| Saludos, agradecimientos, la fecha o la hora | En tu equipo, al instante, sin consultar nada. | No. |
| Las **preguntas frecuentes** y los **Primeros pasos** | En tu equipo, con una respuesta fija tomada de este manual; dice **Respuesta local, sin consultar a OpenRouter**. Funcionan sin clave y sin conexión. | No. |
| Todo lo demás | Con un modelo de OpenRouter, que busca en el manual y el mapa de pantallas solo lo que necesita, más el [capítulo 19](#capitulo-19-que-hago-si) cuando algo falla. Nunca se manda el manual entero. | Sí: se cobra en tu cuenta de OpenRouter. |

Un pedido de acción («Borrá…», «Creá…», «Importá…») nunca recibe una respuesta fija: siempre pasa al agente, que lo puede hacer.

**Sin clave.** Si no cargaste la clave de OpenRouter, la ayuda sigue respondiendo las preguntas frecuentes, los primeros pasos y los saludos; para el resto muestra **La ayuda usa tu cuenta de OpenRouter** con **Abrir Configuración** (para cargarla en **APIs remotas → OpenRouter**, con crédito disponible en la cuenta) y **Ver el manual en línea**.

**Ayuda local (Pro).** Con el **Modo LLM** en **Local** (Configuración → Motores), responde Gemma en el equipo: no necesita clave ni conexión y el diagnóstico tampoco sale del equipo, pero solo usa el manual, no hace acciones y no lee tus documentos. Arriba de la caja de texto lo dice. Si tenés la clave de OpenRouter, **OpenRouter** manda solo esa pregunta al agente completo (y habilita **Mis documentos**). Si falta el modelo, la ayuda te lo indica: descargalo en **Configuración → Modelos locales**. En los demás modos, la línea dice qué modelo de OpenRouter responde.

#### Cuando algo falla: «Diagnóstico»

Para que la ayuda entienda un error, marcá **Diagnóstico** antes de enviar. Se agrega a tu pregunta:

- la versión, la variante (Lite o Pro) y el sistema;
- los modos y modelos elegidos en Configuración;
- qué claves están cargadas, solo como **sí** o **no** (nunca la clave);
- los últimos avisos y errores del registro, **sin rutas, nombres de archivo ni textos entre comillas**, que es donde suelen aparecer los títulos y fragmentos de tus documentos.

**Ver input** muestra el texto exacto antes de mandarlo; **Ocultar** lo cierra. Lo que ves es lo que viaja: EntropIA lo vuelve a limpiar antes de que salga. Un título de documento escrito en el registro sin comillas ni extensión no se puede distinguir de una palabra común: si eso te preocupa, revisá la vista previa.

#### Buscar en tus documentos

Por defecto, la ayuda puede ver colecciones, títulos y estados de procesamiento, pero **no el texto** de tus documentos. Si querés que lo lea —por ejemplo, «¿en qué documento de *Actas 1891* se habla del puerto?»—, marcá **Mis documentos** antes de preguntar. Solo para esa pregunta, el asistente puede buscar pasajes y leer el texto que necesite, y esos fragmentos viajan a OpenRouter. La respuesta lista **De tus documentos** con los títulos usados.

Las dos casillas —**Diagnóstico** y **Mis documentos**— **se apagan solas** después de cada pregunta. El ícono **i** junto a cada una explica qué viaja.

#### Pedirle que haga algo

La ayuda usa las **mismas herramientas MCP** que los [asistentes externos](#asistentes-externos), desde adentro de la aplicación y con el nombre **Ayuda**. No depende de **Permitir asistentes externos**.

- **Consultar** el archivo (listar colecciones, ver lotes, estados, modelos instalados) no pregunta nada.
- **Crear, editar, borrar o lanzar un procesamiento que gasta** pide tu aprobación. Si la herramienta no tiene una aprobación propia —crear o renombrar una colección, editar un documento, preparar o pausar un lote—, aparece el cuadro **La ayuda pide aprobación** con lo que va a hacer, en palabras y con los nombres, y los botones **Aprobar** y **Rechazar**. Si la tiene —borrar, importar, reemplazar texto, empezar un lote pago—, aparece el mismo cuadro de aprobación que para un asistente externo.
- Después, la conversación dice qué pasó: **Aprobado**, **Rechazado**, **No se pudo hacer** o **Venció** (por ejemplo, «Se eliminó la colección «SIMAPE»»).
- Cada pregunta puede usar hasta **8 vueltas** de herramientas (configurable); cada vuelta es una llamada paga a OpenRouter. Si se alcanza el límite, la ayuda lo avisa: **la respuesta puede estar incompleta**. Si el modelo elegido no admite herramientas, responde sin usarlas y lo dice.
- Sus acciones quedan en el registro de auditoría de asistentes con el nombre **Ayuda**. Antes de llegar al modelo, las rutas de archivos de tus resultados se reemplazan por el nombre del archivo o por «[carpeta]».

Ejemplos: «Creá una colección llamada SIMAPE», «Mostrame qué lotes están pausados», «¿Qué modelos locales tengo instalados?» (Pro), «Prepará un lote de embeddings para la colección Prensa».

#### Abrir páginas en el Navegador

Pedile a la ayuda que abra una dirección o que busque algo en el [Navegador](#navegador) y lo hace ella: muestra el Navegador y carga la página en la solapa activa, o en una nueva si se lo pedís. Las búsquedas usan el **Buscador** que elegiste en la página de inicio del Navegador. No pide aprobación, porque no cambia nada de tu archivo: es lo mismo que escribir la dirección en **Dirección**, y valen las mismas reglas (no abre direcciones locales ni de tu red). Ejemplos: «Abrí la página de HLab en el Navegador», «Buscá archivos obreros en una solapa nueva».

#### Preguntas que no están en el manual

Para dudas sobre EntropIA que este manual no cubre, la ayuda puede consultar —solo en modo lectura— la página de EntropIA en el sitio de HLab y el repositorio público del proyecto en GitHub (su árbol de archivos y su documentación), y dice de dónde sacó la respuesta. Son las únicas páginas web que lee ella misma. El repositorio puede describir una versión más nueva que la que tenés instalada: comprobá la versión en la barra inferior.

#### Historial de conversaciones

Las conversaciones se guardan **solo en este equipo** (todavía no viajan con la sincronización). **Historial**, plegado por defecto, muestra cuántas hay; abrilo para ver el título y la fecha de cada una, tocá una para seguirla donde quedó o borrala con **Eliminar conversación**. **Nueva conversación** empieza otra y **Borrar historial** las elimina todas, con confirmación. Se guarda todo lo que se muestra, también los fragmentos de tus documentos cuando usaste **Mis documentos**.

#### Configuración → Ayuda

| Ajuste | Por defecto | Rango | Qué hace |
|---|---|---|---|
| **Modelo** | Vacío | — | Modelo de la ayuda: nunca usa el servidor propio; en **Local** (Pro) muestra el modelo local en solo lectura, en los demás modos ofrece el catálogo de OpenRouter. Vacío usa el modelo general de **APIs remotas**. Conviene uno que admita herramientas. |
| **Contexto del manual (caracteres)** | 24 000 | 4000–60 000 | Cuánto texto del manual y del mapa de pantallas puede recibir el modelo por pregunta. |
| **Largo máximo de la respuesta (tokens)** | 1500 | 200–8000 | Tope de lo que escribe el modelo. |
| **Temperatura** | 0,2 | 0–1 | Más baja, respuestas más previsibles. |
| **Turnos de historial** | 6 | 0–12 | Cuántos turnos anteriores de la conversación se incluyen. |
| **Vueltas máximas del agente** | 8 | 1–20 | Cuántas rondas de herramientas puede usar por pregunta; cada una se cobra. |
| **Respuestas locales** | Activado | — | Responde las preguntas frecuentes en el equipo. Apagado, todas las preguntas van al modelo. |

**Restaurar defaults** vuelve a estos valores. Las preguntas que van al modelo se cobran en tu cuenta de OpenRouter; el diagnóstico y tus documentos solo viajan si los activás en cada pregunta.

#### Siempre al día con la versión instalada

La ayuda trae este manual, sus preguntas frecuentes y el mapa de pantallas **dentro de la aplicación**: cada versión responde con el manual de su propia versión. La primera vez que la usás después de actualizar, EntropIA detecta que el manual cambió y reconstruye su índice de búsqueda local (un archivo aparte en la caché, fuera de tu archivo de trabajo). Lo que se corrija en este manual, la ayuda lo aprende en la próxima versión.

#### Si la ayuda no responde

| Síntoma | Qué hacer |
|---|---|
| Solo contesta preguntas frecuentes o muestra **La ayuda usa tu cuenta de OpenRouter** | Cargá la clave en **Configuración → APIs remotas → OpenRouter** y comprobá que la cuenta tenga crédito. |
| **No se pudo responder. Probá de nuevo.** | Revisá la conexión y el crédito de OpenRouter; si persiste, preguntá con **Diagnóstico**. |
| **Llegó al límite de rondas de herramientas** | Reformulá la pregunta en pasos más chicos o subí **Vueltas máximas del agente**. |
| **El modelo no pudo usar herramientas en este turno** | El modelo elegido no admite herramientas: elegí otro en **Configuración → Ayuda → Modelo**. |
| Responde sobre otra versión | Si citó el repositorio de GitHub, puede describir una versión más nueva: comparala con la barra inferior. |
| No encuentro la burbuja | Está encima del logo de GitHub de la barra inferior; si la arrastraste, vuelve a su lugar al reiniciar. |

> **Importante:** la ayuda se apoya en este manual, pero un modelo de IA puede equivocarse o inventar un paso. Si una indicación no coincide con lo que ves en pantalla, confiá en la pantalla y en este manual, y revisá **Fuentes y pasos**.

---

<a id="capitulo-14-procesamiento-por-lotes"></a>
## Capítulo 14. Procesamiento por lotes

Los lotes permiten procesar varias colecciones a la vez: **OCR** para reconocer texto, **Embeddings** para preparar materiales para compararlos por semejanza, **Entidades** para encontrar personas, lugares y organizaciones, **Tripletes** para extraer relaciones del tipo quién hizo qué, **Corrección OCR** para reemplazar el texto reconocido por una versión corregida, **Resúmenes** para escribir un resumen de cada página y un [esquema propio](#esquema-propio) para armar una tabla con los datos que vos definas. No incluyen transcripción de audio STT ni arman un resumen conjunto de la colección: los resúmenes son de cada página.

![Seleccionar colecciones, revisar tareas y seguir el avance del lote.](images/06-lotes-progreso.svg)

1. Abrí **Laboratorio → Lotes** y seleccioná una o varias colecciones. **Seleccionar todas** marca todas las disponibles.
2. Elegí **OCR** para reconocer palabras en imágenes o PDF (con **Incluir texto nativo** marcado, también pasan por OCR las páginas que solo tienen el texto nativo del PDF, que se reemplaza; las que ya pasaron por OCR se saltean igual), **Embeddings** para preparar una comparación por semejanza, **Entidades**, **Tripletes**, **Corrección OCR**, **Resúmenes**, o varias a la vez. Después, pulsá **Analizar selección**. En Lite, si marcaste Embeddings, Entidades, Tripletes, Corrección OCR, Resúmenes o un esquema y todavía no guardaste la clave de OpenRouter, el botón queda deshabilitado y, al pasar el cursor, indica que primero hay que cargarla en **Configuración → APIs remotas → OpenRouter**. En Pro, se exige la clave de OpenRouter solo para las operaciones configuradas en modo remoto y para **Corrección OCR** por lotes.
   Junto a **OCR**, elegí **OCRL** u **OCRH**. **OCRL** lee en tu equipo, gratis y sin clave, en segundos por página; en Lite, o en Pro si elegiste el motor de Lite, EntropIA pregunta antes de descargar su paquete (67 MiB) si falta. **OCRH** usa GLM-OCR en Lite y el **Modo OCRH** en Pro; en **Local** corre layout + OCRH local (PaddleOCR-VL o GLM-OCR), mucho más lento. Viene elegido **OCRH**, salvo en Pro con el **Modo OCRH** en **Local**, donde viene elegido **OCRL**. Los flujos guardados que ya tenías siguen como antes; los nuevos recuerdan tu elección. En Pro, sin una GPU que pueda correr GLM-OCR, el formulario avisa que OCRH local tarda unos 15 minutos por página. Lo mismo pasa con el botón **OCRH** de un documento: antes de correrlo en el procesador pregunta, y ofrece **Usar OCRL** o **Correr OCRH igual**.
3. Revisá qué documentos y tareas incluye la propuesta. Si el alcance no es correcto, descartala.
4. Cuando termine el análisis, pulsá **Iniciar lote**.
5. Seguí el estado en la pestaña o desde el indicador de lotes de la barra inferior.

No hace falta repetir tareas completas. **Un lote nunca pisa un texto corregido a mano**: si editaste el texto o la transcripción de una página, el lote la deja como está. Los embeddings, las entidades y los tripletes requieren texto: si un documento todavía no lo tiene y también marcaste **OCR**, esperan a que el OCR termine. Un documento que ya tiene entidades o tripletes no se vuelve a procesar. El lote avanza mientras EntropIA está abierta; al cerrar, se detiene. Al reabrir, el aviso de recuperación permite **Mantener pausados** o **Reanudar**. Entrá en **Lotes activos y recuperados → Ver detalle** y revisá pendientes, interrumpidos y fallidos antes de continuar.

- **Pausar / Reanudar:** controlar la ejecución cuando el estado lo permite.
- **Cancelar:** pide confirmación; conserva el trabajo ya confirmado, no deshace el OCR ni los embeddings terminados.
- **Reintentar fallidos:** repetir las tareas fallidas del lote; **Reintentar** actúa sobre una tarea.
- **Ver detalle:** consultar intentos, mensaje o código de error y filtrar por estado. La columna **Documento** enlaza cada unidad con su documento para abrirlo y revisarlo.
- **Prioridad:** en el detalle de un lote que no terminó, elegí **Fondo**, **Alta** o **Interactiva** para decidir qué se procesa antes cuando hay varios lotes.
- **Cargar más:** consultar registros anteriores.

Un OCR terminado sin texto puede contar como completo. Abrí esa página y revisá el resultado; crear otro lote no garantiza que vuelva a procesarla.

Lo que pedís a mano en un documento —por ejemplo, pulsar **OCRH**— pasa adelante de los lotes en segundo plano. En esta pestaña también aparecen los procesos de la [Biblioteca](#biblioteca): la sincronización de una biblioteca de Zotero y el [reprocesamiento de texto](#reprocesar-texto), con su avance, pausa y cancelación. También los lotes que preparó un [asistente externo](#asistentes-externos), que se controlan igual que los tuyos.

En Lite, reconocer texto con OCRH, comparar materiales y extraer entidades, tripletes o un esquema propio depende de servicios por Internet y claves configuradas. En Pro, el lote usa el motor de cada modo de Configuración (**Modo OCRH**, **Embeddings BGE-M3**, **Modo LLM**): con los motores locales no hay costo, pero el equipo trabaja más. Si configuraste el respaldo de Vercel, las entidades, tripletes, esquemas, la corrección y los resúmenes usan Vercel cuando OpenRouter falla; los embeddings no. **Entidades** y **Tripletes** vienen apagadas: en Lite cada documento es una consulta paga a OpenRouter, y la propuesta del lote dice cuántos documentos pasan por cada una antes de que lo inicies. **Corrección OCR** y **Resúmenes** también vienen apagados, y la propuesta dice cuántas páginas pasan por cada una. En Lite, las dos son llamadas pagas a OpenRouter por página. En Pro, **Resúmenes** sigue el **Modo LLM** y corre localmente con Gemma cuando el modo es local (no requiere OpenRouter); en cambio, **Corrección OCR** por lotes todavía requiere una clave de OpenRouter habilitada en la interfaz (aunque exista el corrector local Qwen3-VL para páginas individuales). Los resultados aparecen en el panel derecho de cada documento, igual que si usaras **NER** o **TRIPLET** de a uno, y conviene revisarlos: son una propuesta del modelo. Que el lote muestre avance no garantiza que el servicio esté disponible ni que cada tarea termine correctamente.

<a id="corregir-y-resumir-por-lote"></a>
### 14.1. Corregir el texto o resumir por lote

**Corrección OCR** y **Resúmenes** hacen por lote lo mismo que **OCRC** y **OCRR/Resumen** hacen en un documento ([6.2](#capitulo-6-obtener-texto-de-documentos)), página por página.

**Corrección OCR** usa el prompt de corrección de **Configuración → Prompts** y el modelo de corrección de **Model Params** y reemplaza el texto de cada página por la versión corregida. El original queda guardado: en el documento, **Texto extraído** sobre el visor ofrece **Restaurar OCR original** para volver a él. Cada página se corrige una sola vez y las que ya están corregidas se saltean, así que repetir el lote no vuelve a pagarlas. Los embeddings, las entidades y los tripletes que ya existían quedan como están: la corrección cambia el texto y no rehace lo derivado hasta que vos lo pidas. Dentro del mismo lote, las operaciones que se hacen por primera vez sobre una página esperan su corrección y usan el texto corregido.

**Resúmenes** escribe un resumen de cada página con el prompt de resumen de **Configuración → Prompts** y el modelo de resumen de **Model Params**. Se ve en el documento, en la sección **Resumen** de **Texto extraído** para esa página, y una página que ya tiene resumen se saltea. Si el mismo lote también corrige esa página, el resumen espera la corrección y resume el texto corregido.

En Lite, las dos son llamadas pagas a OpenRouter por página y necesitan la clave guardada en **Configuración → APIs remotas → OpenRouter**. En Pro, **Resúmenes** corre localmente con Gemma según el **Modo LLM** (no requiere OpenRouter), mientras que **Corrección OCR** por lotes todavía requiere una clave de OpenRouter habilitada en la interfaz incluso cuando existe el corrector local para páginas individuales. Conviene revisar el resultado: el modelo puede omitir datos o cambiar el sentido, igual que de a un documento ([6.2](#capitulo-6-obtener-texto-de-documentos)).


<a id="esquema-propio"></a>
### 14.2. Extraer una tabla con tu propio esquema

Las entidades y los tripletes buscan siempre lo mismo. Con un **esquema propio** decidís vos qué datos sacar de cada documento, y el lote arma una tabla con una fila por cada caso que encuentre. Por ejemplo, para partes de un puerto: **barco**, **carga** y **destino**.

1. En **Laboratorio → Lotes**, debajo de las operaciones, buscá **Esquema propio** y pulsá **Nuevo esquema**.
2. Poné un nombre al esquema y, si querés, elegí en **Modelo** uno solo para este esquema: es una lista con búsqueda como en [Nueva investigación](#capitulo-10-investigacion), con el catálogo de OpenRouter o con lo que publica tu servidor propio según el motor activo. **El modelo general** usa el de **Model Params**; cada motor guarda su elección y cambiar de motor la restaura sin borrar la otra. Solo se puede elegir un modelo del catálogo; si el servidor propio publica uno solo, lo elige solo. El catálogo de OpenRouter se carga con la clave guardada; sin ella, el campo lo indica y ofrece **Ir a Configuración**. Agregá un **Campo** por cada dato. En **Qué es** explicá con tus palabras qué tiene que buscar el modelo, por ejemplo «nombre de la embarcación».
3. Si solo necesitás una lista de valores, marcá **Puede repetirse** en el campo. Para extraer varios datos de cada persona en un hogar, elegí **Grupo**, llamalo «Personas» y marcá **Puede repetirse**. Usá **Agregar campo hijo** para incluir nombre y edad. Podés anidar hasta cinco niveles de grupos, por ejemplo para registrar los empleos de cada persona.
4. Pulsá **Guardar esquema**. Queda elegido en **Esquema propio**.
5. Antes del lote completo, probá el esquema: seleccioná una o más colecciones y, en **Prueba con una muestra**, elegí el **Tamaño de la muestra** (de 1 a 10 documentos) y pulsá **Procesar muestra aleatoria**. Solo entran documentos que ya tienen texto; si ninguno lo tiene, pasalos primero por OCR. **Detener** corta la prueba al terminar el documento en curso.
6. Compará los resultados con los documentos. Si hace falta, ajustá los campos, las aclaraciones o el modelo con **Editar** y guardá, o cambiá los parámetros en Configuración. **Volver a procesar esta muestra** usa los mismos documentos y agrega una columna al lado de la anterior, con la versión del esquema, el modelo y los parámetros de cada prueba. **Procesar muestra aleatoria** elige otra muestra; las anteriores siguen en la lista **Muestra** hasta que pulses **Descartar muestra**.
7. Seleccioná las colecciones y pulsá **Analizar selección**. La propuesta dice cuántos documentos pasan por el esquema. Después, **Iniciar lote**.
8. Cuando termine, elegí el esquema y pulsá **Ver resultados**. La tabla muestra una fila por caso, con el documento del que salió.

Los resultados de las pruebas quedan aparte: no aparecen en **Ver resultados** ni en las descargas, y el lote completo procesa también los documentos de la muestra. En Lite, cada documento de cada prueba es una consulta paga a OpenRouter; ese gasto no se suma al consumo que muestran los lotes. En Pro decide el **Modo LLM**: en local, la prueba corre con el modelo local aunque el esquema tenga elegido otro; para comparar modelos de OpenRouter, elegí el modo OpenRouter. Cada columna nombra el modelo que respondió. Si un resultado dice que la respuesta no se pudo leer, no significa que no haya casos: subí **maxTokens** en **Model Params** o probá otro modelo.

**Ver registro** muestra cada grupo por separado. Si se conoce la versión del esquema, podés corregir valores, agregar o quitar registros hijos y guardar. Mientras haya correcciones, el reprocesamiento no reemplaza los resultados de ese documento y esquema. Confirmá **Restaurar original** solo si querés descartar las correcciones de ese registro y quitar su protección.

JSON y JSONL conservan los grupos. **Descargar CSV** genera una planilla para esquemas planos o un ZIP con una tabla principal y otra por cada grupo. Para reunirlas, vinculá `parent_id` con `row_id` de la tabla superior. `ordinal` indica la posición dentro del grupo.

Un documento que ya tiene resultados con ese esquema no se vuelve a procesar. **Editar** cambia el nombre o los campos para los próximos lotes; los resultados anteriores conservan los campos con los que se sacaron. **Borrar** elimina el esquema y todos sus resultados.

El modelo copia lo que encuentra en el texto, pero puede equivocarse o saltearse casos, sobre todo si el OCR tiene errores. Revisá una muestra contra los documentos antes de usar la tabla. En Lite cada documento es una consulta paga a OpenRouter; en Pro, con el **Modo LLM** local, se procesa en el equipo. Los esquemas y sus resultados quedan en este equipo: todavía no viajan con la sincronización.

<a id="flujos-guardados"></a>
### 14.3. Guardar una combinación como flujo

Si siempre procesás tus colecciones con los mismos pasos, guardalos una vez. Marcá las operaciones (y el esquema propio, si usás uno), pulsá **Guardar como flujo**, escribí un nombre —por ejemplo «Partes de puerto»— y **Guardar**. La próxima vez elegilo en **Flujo guardado** y quedan marcadas solas. Un flujo solo recuerda qué marcar: las colecciones las elegís en cada lote. Guardar con un nombre que ya existe lo reemplaza.

---

<a id="capitulo-15-sincronizacion-y-nube"></a>
## Capítulo 15. Sincronización y nube

La sincronización es opcional. Si trabajás en un solo equipo, podés dejarla desactivada. Al activarla, EntropIA envía los datos incluidos en la sincronización a su servicio en la nube. Revisá qué información se sincroniza y las condiciones del servicio antes de iniciar sesión.

### 15.1. Iniciar sesión y sincronizar

1. Abrí **Configuración → Sincronización**.
2. Iniciá sesión o elegí **Registrar cuenta** si todavía no tenés una. La contraseña nueva debe tener al menos 10 caracteres. Después de registrarte, pulsá **Iniciar sesión**: el registro no inicia la sincronización.
3. En **¿Qué querés sincronizar?**, elegí **Solo escritos** (la opción predeterminada) o **Todo**.
4. Usá **Sincronizar ahora** o activá **Sincronización automática** y elegí un intervalo en minutos (mínimo 1). Esos controles se aplican desde su sección, no con el guardado de APIs.
5. Revisá los equipos conectados, el espacio y tu plan. Podés revocar otros equipos; para el actual, cerrá sesión.
6. Para dejar de usar la cuenta en este equipo, usá **Cerrar sesión**. No se pierden los cambios sin sincronizar: esos, y los que hagas sin sesión, se suben cuando vuelvas a entrar con la misma cuenta.

**Qué se sincroniza.** Hay dos opciones y las podés cambiar en cualquier momento:

- **Solo escritos** (predeterminada, con cualquier plan): los documentos de Escritura, con sus imágenes y sus citas.
- **Todo:** además, las colecciones, las fotos, los archivos y el resto de la base de datos. Ocupa más espacio en el servidor.

La elección se aplica a todos tus equipos: la hacés en uno y los demás la adoptan en su próxima sincronización. Queda guardada en tu cuenta, y para cambiarla hace falta conexión. Al elegir **Todo**, EntropIA pide confirmación (**Sincronizar todo**), porque cada equipo sube lo que había quedado sin subir y baja lo que le falta. Los equipos con una versión de EntropIA anterior a esta opción siguen sincronizando todo hasta que los actualices. Volver a **Solo escritos** no borra nada de lo que ya está en el servidor: queda allí hasta que lo quites con **Liberar espacio en la nube** ([15.2](#capitulo-15-sincronizacion-y-nube)).

Debajo de cada opción ves cuánto falta subir desde este equipo, y después el espacio libre en la nube. Si **Todo** no entra en tu plan, no se puede elegir: seguí con **Solo escritos** o usá **Pedir más espacio**. El cálculo cuenta los archivos de este equipo, no los que falte subir desde los demás.

Cuando tu cuenta llega al 80 % de su espacio, el indicador inferior y la pestaña **Sincronización** te avisan, y al 95 % te dicen que está casi llena. Si se llena, los archivos nuevos esperan en tu equipo y lo demás se sigue sincronizando: se suben solos cuando haya lugar. Para tener más, usá **Pedir más espacio** o borrá archivos que no uses.

> **Atención:** con **Solo escritos**, tus fotos y colecciones no quedan respaldadas en la nube. Para protegerlas, hacé [copias de seguridad](#copias-de-seguridad).

EntropIA (Lite y Pro) usa el servicio incluido; no podés cambiar su dirección ni elegir colecciones individuales para sincronizar. Con **Todo**, EntropIA también puede pedirte confirmación si la primera sincronización supera los 500 MiB (unos 525 MB).

### 15.2. Estados, errores y datos

El indicador inferior puede mostrar que la sincronización está al día, que hay actividad, falta de conexión, un error, diferencias entre equipos o un aviso relacionado con la hora del dispositivo. Pulsalo para abrir la configuración y leer más detalles. Si hay diferencias, revisalas antes de asumir que ambos equipos tienen el mismo contenido.

**Usá la misma versión en todos los equipos.** Cuando una versión nueva agrega datos que se sincronizan (por ejemplo, la 1.5.0 sumó la oración de cada relación y el contexto de las colecciones, y la 1.7.0 los alias), el primer equipo actualizado que sincroniza sube el formato de la cuenta; los equipos que todavía no se actualizaron ignoran esos datos nuevos hasta que los actualices. Lite y Pro pueden sincronizar con la misma cuenta.

**Actualizar conflictos** vuelve a consultar los avisos; los detalles se pueden revisar en **Logs**. **Marcar vistos** reconoce el aviso: no permite elegir una versión ni resuelve manualmente la diferencia.

**Rehacer sincronización completa** vuelve a descargar el estado completo desde el servidor conservando los cambios locales que todavía no se subieron; sirve si necesitás reconstruir el estado sincronizado en este equipo. **Re-verificar archivos** encola su reenvío para comprobarlos; no crea una copia de respaldo (para eso están las [copias de seguridad](#copias-de-seguridad)). **Borrar mis datos del servidor** requiere la contraseña y confirmar **Borrar todo**. Elimina los datos remotos, pero conserva los de este equipo. No lo uses como prueba para solucionar un error. **Re-verificar archivos** solo actúa con la opción **Todo**.

**Liberar espacio en la nube** aparece solo con **Solo escritos**. Quita de la nube las colecciones, las fotos y los archivos; tus escritos quedan. Requiere la contraseña y confirmar **Liberar espacio**. No borra nada de tus equipos, pero lo que esté solo en la nube se pierde: antes, asegurate de que tus equipos tengan todo lo que necesitás. El diálogo te avisa si a este equipo le faltan bajar archivos o si nunca terminó de bajar tu biblioteca: lo que falte y no esté en otro equipo se pierde. Si después elegís **Todo**, tus equipos vuelven a subir todo. Lo que se subió en la última hora puede quedar: repetí la operación más tarde. Antes de liberar, actualizá EntropIA y sincronizá en todos tus equipos.

> **Qué viaja y qué no.** Con **Solo escritos** viajan únicamente los manuscritos de Escritura, con sus imágenes. Con **Todo** se sincronizan las colecciones (con su [Contexto para la IA](#contexto-ia)), documentos y sus archivos, textos, notas, tópicos, anotaciones, entidades y sus [alias](#alias-de-entidades), relaciones (con su oración de origen), resúmenes, embeddings y conversaciones del Chat. Los manuscritos de **Escritura** también se sincronizan, con sus imágenes, y se pueden compartir con otra cuenta ([11.8](#compartir-manuscrito)); las investigaciones terminadas o fallidas viajan con su informe ([10.4](#capitulo-10-investigacion)). **No** se sincronizan el catálogo ni los PDF de la [Biblioteca](#biblioteca) (cada equipo los sincroniza desde su Zotero, y sus anotaciones viajan a través de Zotero), las **Versiones anteriores** de transcripciones (`transcription_versions`), los asistentes externos emparejados y sus carpetas de entrada, las conversaciones del chat de ayuda, el historial de procesos de cada documento, los esquemas propios y sus tablas, los flujos guardados, las colecciones de ejemplo, las claves de los proveedores ni las preferencias de Apariencia. Cuando el servidor admite el canal derivado de Biblioteca, sí se sincronizan los resultados pagos de OCR por página y embeddings derivados de esas obras, para que otro equipo de la misma cuenta no vuelva a pagarlos ([12.4](#biblioteca)).

![Decidir, iniciar sesión, configurar y revisar el estado de sincronización.](images/14-sincronizacion-opcional.svg)

### 15.3. Solicitar otro plan de sincronización

Si necesitás otra capacidad, abrí **Solicitar cambio de plan**, elegí un plan del catálogo disponible, agregá una nota opcional y pulsá **Enviar solicitud**. **Solicitud en revisión** significa que debe revisarla un administrador: no es un pago ni un cambio inmediato. Los planes de sincronización no aportan créditos a OpenRouter, AssemblyAI ni GLM-OCR.

---

<a id="capitulo-16-configuracion-y-herramientas-generales"></a>
## Capítulo 16. Configuración y herramientas generales

![Captura de Configuración en Lite recién instalada: tarjetas de OpenRouter, Respaldo Vercel AI Gateway y AssemblyAI todavía sin clave guardada, y la fila de pestañas, incluidas Asistentes y Apariencia.](images/EntropIA-Configuracion.webp)

Abrí **Configuración** con el botón de engranaje de la barra superior. Lite tiene **13 pestañas** y Pro tiene **15 pestañas**, porque suma **Motores** (la pestaña inicial en Pro) y **Dependencias de IA**. Si salís de Configuración o pulsás **Esc** con cambios sin guardar, aparece un aviso para volver a guardar o confirmar con **Descartar cambios**:

| Pestaña | Para qué sirve | Recomendación inicial |
|---|---|---|
| **Motores** *(solo Pro, inicial)* | Elegir dónde corre cada tarea (**Modo LLM**, **Modo STT**, **Modo OCRH**, **Embeddings BGE-M3**, **Motor de OCRL** y **Detección de diseño de página**) ([16.7](#motores-locales-pro)). | Empezá por acá en Pro para decidir qué corre local y qué va a la nube. |
| **Modelos locales** | Descargar, seguir el avance y borrar los modelos locales: en Lite, el **Paquete de OCRL** y **Recorte de página**; en Pro, también los demás (**Gemma**, **BGE-M3**, **Reranker RAG**, **GLM-OCR**, **PaddleOCR-VL 1.6 GGUF**, **Qwen3-VL**) y el servidor local `llama-server` ([16.7](#motores-locales-pro)). | Descargá solo los modelos de las tareas que vayas a usar en local. |
| **APIs remotas** | Conectar y encender o apagar los servicios que reconocen texto, transcriben audio y ayudan con tareas de IA. | Configurá solo los que vayas a usar; probá la conexión y guardá. |
| **Prompts** | Revisar las instrucciones que EntropIA sigue al corregir texto, resumir o proponer nombres y relaciones. | Conservá los valores iniciales si no necesitás cambiarlos. |
| **Model Params** | Ajustar el modelo y la forma en que prepara cada respuesta. | Dejá los valores predeterminados. |
| **RAG Params** | Elegir qué pasajes de tus documentos consulta el Chat, cuántos usa y cuánto de la conversación previa considera. | Dejá los valores predeterminados hasta tener una necesidad concreta. |
| **Agente** | Ajustar los parámetros del [Agente de investigación](#capitulo-10-investigacion): salida, red y reintentos, archivo, recuperación y preguntas. | Dejá los valores por defecto; cambian solo las investigaciones que crees después. |
| **Sincronización** | Conectar la cuenta y compartir datos entre equipos. | No la actives si no necesitás usar más de un equipo. |
| **Asistentes** | Permitir que un asistente externo (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor u otro asistente MCP) consulte el archivo, conectarlo con un clic, darle permisos y elegir sus carpetas de entrada ([13.4](#asistentes-externos)). | Dejala apagada si no usás un asistente externo. |
| **Ayuda** | Modelo, contexto, largo de respuesta, temperatura, historial, vueltas del agente y respuestas locales del chat de ayuda ([13.5](#ayuda-en-la-app)). | Dejá los valores por defecto; vacío en el modelo usa el modelo general. |
| **Dependencias de IA** *(solo Pro)* | Preparar EntropIA Pro con un clic, activar GPU NVIDIA, consultar el inventario de modelos/servidores locales y reparar o reiniciar el entorno ([16.7](#motores-locales-pro)). | Revisala si un motor local no responde o para preparar el equipo desde cero. |
| **Logs** | Leer mensajes de actividad y error. | Anotá el mensaje visible antes de compartirlo con soporte. |
| **Copias** | Elegir la carpeta y la frecuencia de las copias de seguridad, y hacer una al momento. | Elegí una carpeta en otro disco y activá una copia automática. |
| **Mantenimiento** | **Índice de búsqueda → Unir palabras cortadas con guion al final de línea** (activada por defecto) y revisión/reparación de versiones de imágenes que no coinciden con su layout ([16.6](#mantenimiento)). | Usala si ves avisos de «otra versión de la imagen» en muchos documentos. |
| **Apariencia** | Cambiar tema, contraste, zoom de interfaz, tipografía e idioma. | Ajustá la legibilidad antes de comenzar una sesión larga. |

En **Pro**, toda la configuración local se concentra en tres pestañas: **Motores**, **Modelos locales** y **Dependencias de IA** ([16.7](#motores-locales-pro)). Lite solo tiene **Modelos locales**: su único motor de reconocimiento de texto local es OCRL.

<a id="laboratorio"></a>
**Laboratorio.** **Lotes** y **Alias** no están en Configuración. Abrí **Laboratorio** con el ícono de tubos de ensayo de la barra superior, justo después de **Agente de investigación**:

| Pestaña | Para qué sirve | Recomendación inicial |
|---|---|---|
| **Lotes** | Procesar varias colecciones: OCR, embeddings, entidades, tripletes, corrección OCR, resúmenes y esquemas propios; seguir también la sincronización de la Biblioteca. | Ejecutá primero una prueba con una colección pequeña. |
| **Alias** | Ver, editar y borrar los [alias de entidades](#alias-de-entidades) y revisar las **Sugerencias**. | Aceptá solo los grupos que comprobaste. |

### 16.1. Configurar proveedores

En **APIs remotas**, cada una de las cinco tarjetas de proveedor (**OpenRouter**, **Respaldo: Vercel AI Gateway**, **AssemblyAI**, **GLM-OCR** y **Zotero**) incluye además el interruptor **Usar esta API**: apagarlo pausa el uso de ese servicio sin borrar la clave guardada en el llavero del sistema, y volver a encenderlo la reactiva de inmediato. En Lite, la tarjeta **OCR de la Biblioteca** elige con qué se leen las páginas escaneadas de tus obras de Zotero: **OCRH**, el valor inicial, u **OCRL** ([12.4](#biblioteca)).

1. Buscá el proveedor de la tarea que necesitás y asegurate de que **Usar esta API** esté encendido.
2. Pegá la clave de acceso en **API Key**. Usá el control para mostrarla u ocultarla al revisarla.
3. Pulsá **Probar conexión**.
4. Cuando la prueba sea correcta, pulsá **Guardar cambios**.

| Proveedor | Funciones que lo utilizan (en Pro, cuando elegís el modo remoto o automático) |
|---|---|
| **GLM-OCR / z.ai** | OCRH de imágenes y PDF compatibles. |
| **AssemblyAI** | Transcribe audio y permite dictar con el micrófono. El selector **Identificación de hablantes en audio de colección** controla la separación de intervenciones en STT; el dictado no usa esa identificación. |
| **OpenRouter** | Corrección, resúmenes, Chat, Investigación, agente de Escritura, entidades, relaciones, esquemas propios, embeddings y búsqueda por significado en la Biblioteca. Tiene campos separados para **Modelo generativo** y **Modelo de embeddings**. También usa esta clave el [chat de ayuda](#ayuda-en-la-app). |
| **Servidor OpenAI-compatible (opcional)** | Campo de la tarjeta de OpenRouter. Si escribís la dirección de un servidor propio compatible con la API de OpenAI (vLLM, Ollama o una pasarela), la generación remota de texto va a ese servidor en vez de a OpenRouter, con el modelo ya configurado y sin clave. |
| **Respaldo: Vercel AI Gateway** | Opcional. Si OpenRouter no responde, está saturado o se quedó sin crédito, los pedidos de texto van a Vercel con el mismo modelo. |
| **Zotero** | Opcional. Guarda una clave de la Web API de Zotero. La usan las [anotaciones de la Biblioteca](#anotaciones-zotero) (necesitan permiso de escritura en la biblioteca personal) y **Copiar a Zotero** del Navegador, que con ella completa los campos vacíos de una obra que ya estaba en Zotero. **No** hace falta para citar, sincronizar ni buscar en la Biblioteca, que usan el Zotero de este equipo. |

Una clave válida no garantiza que el servicio esté funcionando ni que tu cuenta permita más usos en ese momento. Antes de enviar material sensible, revisá cómo trata los datos el servicio. EntropIA envía el contenido necesario para reconocer, transcribir o generar una respuesta.

**Obtener API key** abre el sitio del proveedor; la cuenta y su facturación se gestionan allí. Los campos permiten mostrar u ocultar la clave y señalan cuando hay una guardada en el almacén del sistema. No la incluyas en capturas ni mensajes de soporte.

**Servidor OpenAI-compatible.** Sirve para usar modelos que corren en tu propia máquina o en un servidor de tu institución. Escribí su dirección base (por ejemplo `http://localhost:11434/v1` para Ollama): mientras esté completa, la generación remota de texto va a ese servidor en vez de a OpenRouter, sin clave y sin respaldo de Vercel, y los errores nombran al servidor. Cada campo de modelo muestra entonces lo que publica ese servidor (`GET <base>/v1/models`): sin sugeridos, con la lista completa; si publica un único modelo, lo elige solo; si el modelo guardado ya no está, avisa **«{id}» no está en el catálogo: se mantiene hasta que elijas otro.** y lo conserva; si el servidor no responde, avisa **No se pudo cargar el catálogo: …** y no acepta una selección nueva, y si no lista ninguno muestra **El servidor no listó ningún modelo.** OpenRouter y el servidor propio guardan una elección separada por función: cambiar de motor restaura cada una y nunca borra la otra. Los embeddings y el reordenamiento siguen usando OpenRouter (o los motores locales de Pro). Vaciá el campo para volver a OpenRouter. El Chat de investigación y la Ayuda nunca van al servidor propio; Investigar y el agente de Escritura siempre usan OpenRouter.

Cada campo de modelo es una lista con búsqueda cuyas opciones dependen del motor que lo atiende. En **Local** (Pro) muestra el modelo local en solo lectura: el modelo de texto configurado en **Modelos locales** para generación y el modelo local de corrección para OCRC, con **Lo ejecuta el motor local (solo lectura).** Con OpenRouter, el desplegable vacío ofrece primero los sugeridos (`openai/gpt-6-luna`, `anthropic/claude-haiku-5.5`, `google/gemini-2.5-flash-lite`, `z-ai/glm-5.3-flash`, `minimax/minimax-m3.1-flash`) cuando están disponibles, y al escribir busca en todo el catálogo por identificador y nombre, hasta 50 coincidencias (**{count} más: seguí escribiendo para acotar**). Solo se puede elegir un modelo del catálogo. En OpenRouter, conservá un identificador válido para **Modelo generativo** y otro compatible para **Modelo de embeddings**. En **Automático** (Pro), el campo muestra el modelo remoto con **Modo automático: el modelo local ({model}) responde primero; este campo edita el modelo remoto.** Los valores predeterminados actuales son **`openai/gpt-6-luna`** como modelo general, **`google/gemini-2.5-flash-lite`** para corrección OCR (en **Model Params**), **`baai/bge-m3`** para embeddings y **`cohere/rerank-4-fast`** como *reranker* en Lite (en **RAG Params**). Un modelo que aparece en una captura es un ejemplo de esa instalación, no una recomendación ni una garantía de disponibilidad.

**Respaldo de Vercel.** En la tarjeta **Respaldo: Vercel AI Gateway**, el enlace lleva a la página de claves de Vercel. Pegá la **Clave de Vercel AI Gateway**, pulsá **Guardar** y después **Probar conexión**: **Conexión lista: Vercel contestó** confirma que funciona. Vercel no atiende pedidos hasta que la cuenta tenga una tarjeta de crédito cargada; la prueba lo avisa. El respaldo cubre corrección, resúmenes, entidades, tripletes, esquemas propios y el Chat. No cubre **Investigar**, el **Agente de Escritura**, los embeddings ni el reordenamiento de pasajes, que siguen dependiendo de OpenRouter. **Borrar** quita la clave.

**Clave de Zotero.** En la tarjeta **Zotero**, pegá la **API key de Zotero** creada en zotero.org y pulsá **Verificar clave**: se muestran la cuenta y los permisos sobre la biblioteca personal y los grupos. Los cambios hechos por la Web API llegan a tu Zotero local cuando Zotero sincroniza.

**Quitar una clave.** Junto a cada clave guardada (OpenRouter, AssemblyAI, GLM-OCR y Zotero) hay un botón **Quitar clave de …**. Pide confirmación, borra la clave del almacén del sistema y deja sin configurar las funciones que la usan hasta que cargues otra.

**Probar conexión no guarda la clave.** Después de **Guardar cambios**, el campo puede quedar vacío mientras el estado indica que hay una credencial almacenada; eso no significa que se haya borrado. Con el campo vacío, la prueba puede usar la clave guardada. Una conexión correcta tampoco garantiza cuota ni disponibilidad de todos los modelos. La prueba de GLM-OCR hace una solicitud real al proveedor sobre una imagen de prueba.

### 16.2. Prompts, Model Params, RAG Params y Agente

**Prompts** permite revisar o cambiar las instrucciones. Conservá el marcador **`{text}`**, que inserta el material a procesar. **Validar cambios** señala requisitos faltantes; **Restaurar default** recupera el texto inicial. Guardá después de restaurar. Si el guardado te lleva a otra pestaña, corregí el parámetro señalado: también se validan los ajustes de modelos y RAG.

**Model Params** organiza ajustes para tareas como corregir texto, resumir o proponer nombres y relaciones. **RAG Params** permite elegir qué pasajes de tus documentos consulta el Chat, cuántos usa y cuánto de la conversación previa conserva. Para el uso habitual, dejá estos controles como están. Si los cambiás, anotá los valores anteriores.

Referencia avanzada de **Model Params**, por proceso (corrección OCR, resumen, NER y tripletas):

| Parámetro | Rango o función |
|---|---|
| `model` | Lista con búsqueda del modelo para ese proceso, según el motor que lo atiende; solo admite modelos del catálogo. |
| `temperature` | 0–2; regula variación de la respuesta, no exactitud factual. |
| `maxTokens` | 1–16000; limita la longitud de salida. |
| `topP` / `topK` | 0–1 / 0–1000; ajustan la selección de salida. |
| `presencePenalty` / `frequencyPenalty` | −2 a 2; penalizaciones de presencia y frecuencia. |
| `stopSequences` | Hasta 4 secuencias, una por línea, que detienen la salida. |
| **Razonamiento** | Cuánto piensa el modelo antes de responder: **Por defecto del modelo**, **Apagado**, **Bajo**, **Medio** o **Alto**. Lo que piensa cuenta dentro de `maxTokens`, así que un modelo que razona mucho puede devolver una respuesta vacía o tardar demasiado. La app le pregunta al servidor si el modelo razona: si no, el control queda deshabilitado; si solo prende o apaga el razonamiento, como muchos modelos de Ollama, ofrece **Apagado** y **Encendido**. NER arranca en **Apagado**. Vale para OpenRouter y el servidor propio, no para el motor local de Pro. |

La ficha **Writing agent** es la del **Agente** de **Escritura** (Ortografía, Redacción, Claridad y las demás acciones). Solo tiene `model`, `temperature`, `maxTokens` (1024–131072) y **Razonamiento**, porque el agente no usa los otros parámetros; siempre consulta OpenRouter, aunque haya un servidor propio, y no hereda el modelo general. Su desplegable es el de OpenRouter (sugeridos primero, catálogo completo al escribir). Arranca con `anthropic/claude-sonnet-5.5`, razonamiento **Medio** y 16384 tokens.

En **RAG Params**, el modelo de *reranker* reordena los pasajes recuperados y no reemplaza al modelo que redacta la respuesta. El modelo del Chat nunca va al servidor propio: en **Local** muestra el modelo local en solo lectura y en los demás modos ofrece el catálogo de OpenRouter. Cambiá un ajuste por vez y compará con una consulta conocida; los límites del proveedor pueden ser más restrictivos que los del formulario. El chat también tiene **Razonamiento**, el mismo control de Model Params, que arranca en **Medio**; el chat solo usa OpenRouter, así que ahí se verifica si el modelo razona.

**Agente** reúne los **Parámetros del Agente de Investigación**, en cinco grupos:

| Grupo | Qué ajusta |
|---|---|
| **Modelo y salida** | El tope de salida, la temperatura y el **Razonamiento** de cada respuesta del modelo. El razonamiento arranca en **Medio**; si el modelo no razona, el selector queda deshabilitado. |
| **Red y reintentos** | Cuánto espera cada intento antes de abortar y las esperas entre reintentos. |
| **Archivo** | El tamaño de los lotes y fragmentos de texto que el agente lee del corpus, y la ventana de las citas. |
| **Recuperación** | Cuántos candidatos trae cada búsqueda, cómo se fusionan y reordenan y cuántos caracteres tiene cada fragmento. |
| **Aclaración y consultas** | Cuántas preguntas hace como mínimo antes de armar el plan y cuántas consultas prepara por modalidad. |

Cada campo muestra su valor **Por defecto**, y **Restaurar valores por defecto** los recupera todos. Los valores numéricos usan el control − / valor / +: los botones − y + suben o bajan dentro del rango y el valor también se puede escribir a mano. Un valor fuera de rango muestra el motivo y no se guarda. Los parámetros **se congelan al crear la investigación**: cambiarlos acá no altera las que ya existen, solo las que crees después.

### 16.3. Apariencia, idioma y accesibilidad visual

Abrí **Configuración → Apariencia**. Los ajustes visuales ya no están en la barra superior. Se aplican al elegirlos; no cambian el contenido de los documentos.

- **Tema:** **Oscuro**, **Cálido**, **Claro**, **Lite**, **Papel**, **Bosque** o **Vibrante**. **Papel** imita el papel de archivo y es cómodo para leer escaneos durante horas; **Bosque** es oscuro con detalles verdes; **Vibrante** es el más llamativo, violeta y fucsia. Todos mantienen el texto legible en los tres niveles de contraste. «Lite» es el nombre de un tema visual; no es un cambio de producto a Pro.
- **Contraste:** **Contraste suave**, **Contraste normal** o **Contraste alto**.
- **Zoom:** pulsá **+** o **−**, o **Restablecer zoom**. El intervalo es 75 %–125 % en pasos de 5 %. En Windows podés usar **Ctrl +**, **Ctrl −** y **Ctrl 0**.
- **Tipografía:** opciones **Académica**, **Moderna**, **Editorial** y **Archivo**.
- **Idioma:** **Español**, **English**, **Português** o **Français**. Cambia los textos de la interfaz, no el idioma de tus documentos. En portugués y en francés, las etiquetas de los pasos del asistente de Ayuda y las instrucciones para conectar asistentes todavía aparecen en inglés; las preguntas frecuentes de la Ayuda y el manual en el que busca siguen el idioma elegido.

La navegación se maneja fuera de Apariencia:

- **Panel lateral:** en una sola pantalla y dentro de Colecciones, **Ctrl+B** contrae o muestra el explorador. En vista dividida, el explorador se abre como panel sobre el área activa; ver [pestañas y vista dividida](#pestanas-y-vista-dividida).
- **Pestañas y vista dividida:** permiten trabajar con hasta cuatro recorridos y ver dos a la vez desde la barra superior.

### 16.4. Base de datos, estado y avisos

El botón **Base de datos** abre **Consulta DB**, una página de solo lectura para consultar listas de datos, buscar y ordenar sus elementos y descargar una tabla como JSON o CSV. No permite recuperar documentos ni guardar una copia de seguridad completa.

![Captura de Consulta DB: selector de tabla, filtro simple, filas por página, datos, controles de copia y descarga JSON o CSV.](images/EntropIA-Base.webp)

1. Elegí una **Tabla** en el selector.
2. Usá **Filtro simple** para acotar lo que ves.
3. Pulsá una cabecera para ordenar y elegí **25, 50 o 100 Filas por página**.
4. Usá los controles de copia o ampliación para leer una celda larga; Esc cierra la ampliación.
5. Si necesitás compartir datos, elegí **JSON** o **CSV** y revisá el archivo descargado antes de enviarlo: puede contener texto de tus fuentes.

La descarga respeta el filtro y el orden y contiene **todas las filas coincidentes, no solo la página visible**. Para descargar toda la tabla, limpiá **Filtro simple** antes de exportar.

No hace falta usar esta herramienta para importar, reconocer texto o escribir. Es una consulta avanzada, no un editor de base de datos ni un mecanismo de restauración: para eso están las [copias de seguridad](#copias-de-seguridad).

La barra inferior también muestra los lotes, la sincronización y, cuando corresponde, la campana de notificaciones. Un aviso de actualización puede ofrecer **Ver actualización**, que abre la ficha de Microsoft Store; no instala la actualización.
El pie también incluye enlaces a GitHub y HLab.

### 16.5. Consultar registros para pedir ayuda

En **Configuración → Logs**, **Refrescar** actualiza la vista y **Copiar** copia los últimos 20 registros mostrados. **Abrir carpeta** permite acceder a los archivos de registro; **Limpiar** borra los registros correspondientes. Conservá el mensaje necesario antes de limpiar y revisá si contiene rutas o datos sensibles antes de compartirlo.

<a id="mantenimiento"></a>
### 16.6. Mantenimiento: índice de búsqueda y versiones de imágenes

**Configuración → Mantenimiento** reúne dos herramientas de mantenimiento sobre tu archivo:

**Índice de búsqueda → Unir palabras cortadas con guion al final de línea.** Activada por defecto, hace que la búsqueda encuentre «trabajadores» aunque el OCR haya dejado «trabaja-» y «dores» en dos líneas distintas. No modifica el texto guardado de ningún documento; si la cambiás, el índice de búsqueda se reconstruye automáticamente en segundo plano.

**Revisar versiones de imágenes.** Las versiones anteriores a la 1.6.0 no registraban de qué archivo salía el layout de una imagen, y una imagen editada podía quedar mostrando una versión distinta de aquella sobre la que se calcularon sus cajas:

1. Pulsá **Revisar**. Se muestra el avance (**Revisando N de M imágenes…**). No cambia nada todavía.
2. Leé el **Resultado de la revisión**: cuántas imágenes con layout se revisaron, cuántas coinciden, cuántas **Muestran una versión anterior a la de su layout** (reparables) y los casos que no se tocan automáticamente (más de una versión coincide, la versión que coincide es posterior al layout, ninguna coincide o falta el archivo).
3. En **Imágenes a reparar**, cada fila dice qué muestra y de qué versión es el layout. Marcá las que quieras (**Seleccionar todas** / **Ninguna**). **Anotar también el origen de N layouts anteriores** registra de qué archivo salieron los layouts viejos que coinciden sin ambigüedad.
4. En **Imágenes con el layout de otra versión**, aparecen las imágenes cuyo layout necesita revisarse o recalcularse a mano (por ejemplo, imágenes más nuevas que su layout). Cada fila ofrece el botón **Abrir**, que abre esa imagen en una pestaña nueva directamente en la pestaña **Layout**.
5. Pulsá **Aplicar** y confirmá. **No se borra ni se modifica ningún archivo**: solo cambia qué versión se muestra. Al terminar, **Listo** dice cuántas imágenes se repararon.

Si el archivo cambió entre la revisión y la aplicación, no se aplica nada y hay que volver a revisar. Cada reparación queda en el [historial de procesos](#historial-de-procesos).

<a id="motores-locales-pro"></a>
### 16.7. Motores, modelos locales y dependencias de IA (solo Pro)

EntropIA Pro trae motores de IA que corren en tu equipo y organiza su configuración en tres pestañas: **Motores** (pestaña inicial en Pro), **Modelos locales** y **Dependencias de IA**. La primera vez que abrís Pro descarga su **base de IA** (unos 2,2 GB, verificada con firma) y después instala las dependencias; un aviso muestra el avance y permite pausar o reintentar. Los modelos más grandes se descargan desde **Modelos locales** o con **Preparar EntropIA Pro**.

#### Pestaña Motores

| Ajuste (en **Motores**) | Opciones | Notas |
|---|---|---|
| **Modo LLM** | **Local**, **OpenRouter**, **Automático** | El modelo local (Gemma) corre con llama.cpp, sin conexión. Automático prioriza el local y usa OpenRouter como respaldo. Afecta resúmenes (incluidos los lotes), relaciones, esquemas, Chat, ayuda local y la selección de Qwen3-VL en `OCRC`. |
| **Embeddings BGE-M3** | **API OpenRouter** o **Local ONNX** | **Carpeta del modelo local BGE-M3** permite apuntar a otra carpeta con `model.onnx`, `model.onnx_data` y `tokenizer.json`. |
| **Modo STT** | **Local**, **AssemblyAI**, **Automático** | **Motor STT local**: **Parakeet (rápido)** (unos 2,5 GB, 25 idiomas; no requiere el entorno Python) o **Whisper** (requiere Faster Whisper en **Dependencias de IA**). **Detectar hablantes**: hasta 4, solo Parakeet (unos 400 MB más). |
| **Modo OCRH** | **Local**, **GLM-OCR (z.ai)**, **Automático** | **Motor OCRH local**: **Automático** (GLM-OCR local o PaddleOCR-VL 1.6 GGUF en GPU si están instalados; si no, PaddleOCR-VL en CPU), **GLM-OCR local** (~1,4 GB, GPU ≥4 GB VRAM), **PaddleOCR-VL 1.6 GGUF** (en GPU vía `llama-server`) o **PaddleOCR-VL** (CPU). Se cambia sin reiniciar. |
| **Motor de OCRL** | **PP-DocLayoutV3 + PP-OCRv5 Latin** (predeterminado) o **PP-DocLayoutV4 + PP-OCRv6 Tiny** | El primero viene con la base de IA de Pro y es el que Pro ya usaba: actualizar no te cambia el motor, salvo que hubieras elegido el perfil **Rápido (PP-OCRv6 Tiny)** de versiones anteriores: ese perfil ya no existe y, para seguir con Tiny, hay que elegir el segundo. El segundo es el de EntropIA Lite, la opción más rápida: en las pruebas del proyecto tardó cerca de la mitad y encontró menos palabras. Se descarga una sola vez (67 MiB), la primera vez que usás OCRL después de elegirlo y de preguntarte, o desde **Modelos locales**. El motor elegido vale para el botón **OCRL**, los lotes y la Biblioteca. |
| **Detección de diseño de página** | **Umbral de detección de cajas** (`0,1` a `0,9`; predeterminado `0,4`) | Usa `PP-DocLayoutV3` antes de leer, compartido por OCRL con PP-OCRv5 Latin y OCRH local (GLM-OCR y PaddleOCR-VL) para detectar las mismas cajas de texto, títulos e imágenes. PP-DocLayoutV4 no usa este umbral. Más bajo encuentra más cajas (y más ruido de márgenes); más alto puede perder títulos. Aplica desde la próxima página que proceses. |

#### Pestaña Modelos locales

Reúne las tarjetas de descarga y gestión de los modelos instalados en el equipo, con estado, barra de progreso, **Descargar modelos**, **Reintentar descarga** y botones para liberar espacio (**Borrar modelos** o **Borrar paquete de OCRL**). En Lite muestra solo el paquete de OCRL y el recorte de página:

- **Modelo local:** archivo GGUF para Chat, resúmenes, relaciones, esquemas y ayuda local. Sin él, esas funciones usan OpenRouter (si está configurado) o quedan deshabilitadas.
- **Embeddings BGE-M3:** descarga del modelo ONNX local.
- **Reranker RAG local:** `BGE Reranker v2 M3` (unos 561 MB) para reordenar los pasajes del Chat en el equipo.
- **GLM-OCR local:** modelos (~1,4 GB) para OCRH de alta precisión en GPU (≥4 GB de VRAM).
- **PaddleOCR-VL 1.6 GGUF:** variante GGUF de PaddleOCR-VL acelerada en GPU a través de `llama-server`.
- **Corrector local (Qwen3-VL):** modelo de 4B (~2,9 GB, GPU ≥6 GB de VRAM). En **Modo LLM** **Local** o **Automático**, `OCRC` lo prefiere automáticamente cuando está instalado y hay una GPU compatible, aunque tengas una clave de OpenRouter guardada.
- **Paquete de OCRL (PP-DocLayoutV4 + PP-OCRv6 Tiny):** el motor de OCRL de Lite (67 MiB); en Pro solo hace falta si lo elegís en **Motor de OCRL**. Podés quitarlo cuando quieras con **Borrar paquete de OCRL**.

**Servidor local (`llama-server`).** GLM-OCR local, **PaddleOCR-VL 1.6 GGUF**, el corrector **Qwen3-VL** y **Gemma 4 en GPU** (para el Chat interactivo y la ayuda local) comparten el servidor local `llama-server`. La app detecta tu placa de video y descarga con **Descargar llama-server** la compilación que corresponde: **CUDA** en Windows con GPU NVIDIA (~656 MB), **Vulkan** en Windows con GPU AMD o Intel (~33 MB), **ROCm/HIP** en Linux con GPU AMD o Intel (~244 MB, con respaldo **Vulkan** de ~32 MB) y **Metal** en macOS con Apple Silicon (~12 MB). En Linux Pro (`.deb`), la compilación CUDA de `llama-server` ya viene incluida en el instalador. Se requieren al menos 4 GB de memoria de video para OCRH en GPU y 6 GB para Qwen3-VL o la IA de texto en GPU; la tarjeta avisa cuando la placa no alcanza. Sin una GPU compatible, la tarjeta indica que no se descarga y conviene usar PaddleOCR-VL en CPU y corrección por OpenRouter. Los modelos y el servidor quedan en las carpetas de la app y no entran en las copias de seguridad: se vuelven a descargar.

#### Pestaña Dependencias de IA

- **Preparar EntropIA Pro:** botón de un clic que instala el runtime base, las dependencias de Python y todos los modelos locales elegibles para tu equipo. Descarga **un archivo a la vez**, comprueba antes el espacio libre en disco y permite reanudar o reintentar si se interrumpe la conexión.
- **Tu equipo tiene una GPU NVIDIA → Usar la GPU:** cuando detecta una GPU NVIDIA con al menos 8 GB de VRAM y controlador actualizado (≥576 en Windows o ≥575 en Linux), ofrece este interruptor para descargar y activar el paquete CUDA del runtime local.
- **Modelos y servidores locales:** inventario resumido con el estado de cada runtime, servidor y modelo disponible en el equipo.
- **Base de IA y componentes de Python:** lista el estado de Python, PaddleOCR, Faster Whisper (solo necesario si elegís Whisper como motor STT), spaCy y su modelo español, con **Instalar** por componente o todos juntos. Si la base de IA no se pudo preparar, explica por qué (sin conexión, versión sin base publicada, fuente no confiable) y ofrece **Reparar runtime**. **Confirmar reseteo del entorno** borra el entorno local para reinstalarlo desde cero. Una insignia en la pestaña avisa cuando algo necesita atención.

Un asistente externo o el chat de ayuda con permiso de edición pueden consultar este estado y poner en marcha descargas de cualquiera de los 9 componentes locales (incluidos `paddle_vl`, `parakeet` y `llama_server`) con la herramienta MCP `models_setup`; no gasta, pero baja varios GB.

---

<a id="capitulo-17-exportar-y-descargar"></a>
## Capítulo 17. Exportar, descargar y respaldar

Elegí el formato según lo que quieras conservar. Los botones de exportación no son equivalentes y no todos incluyen archivos originales. Para guardar **todo** —base de datos y archivos— usá las [copias de seguridad](#copias-de-seguridad).

| Desde | Acción/formato | Qué guardar o tener en cuenta |
|---|---|---|
| Colección | **Descargar el texto de la colección**: TXT, Markdown, PDF, Word o CSV. | Todo el texto extraído de la colección en un archivo, documento por documento, marcando el texto nativo. |
| Colección | **Exportar a EntropIA Web** | Envía la colección directamente a tu cuenta. |
| Colección | **Descargar archivo para EntropIA Web** | Guarda datos de la colección y, si lo marcás, sus imágenes y PDF. No incluye los audios. No podés usarlo para reconstruir la colección. |
| Documento → **Texto extraído sobre el visor**, en PDF/imágenes | **Copiar** y **Descargar** como Markdown, PDF o Word (`.docx`). | Texto OCR de la página seleccionada. La transcripción de audio no tiene ese menú; copiá su campo editable manualmente. |
| Chat de investigación | Descargar conversación como PDF desde el historial. | Guarda en Descargas las preguntas, respuestas y títulos de fuentes, no los archivos originales. |
| Investigación | Descargar como Markdown, HTML o Word (`.docx`). | Guarda el informe y las fuentes disponibles; no hay opción PDF en esa pantalla. |
| Escritura | **Descargar** como Markdown, HTML o Word (`.docx`). | Guarda el manuscrito actual; Escritura no ofrece descarga PDF. |
| Escritura → Exportar | Elegir cómo aparecen las citas y activar **Incluir bibliografía**. | Son preferencias de descarga, no un botón para descargar. La bibliografía incluye las obras de Zotero citadas. |
| Análisis textual de colección | Descargar gráfico como PNG. | Guarda el gráfico de frecuencias, no los documentos originales. |
| Relaciones 3D | **Guardar la red para Gephi (.gexf)** | La red visible (nombres y relaciones) en formato GEXF, para Gephi u otras herramientas de redes. |
| Documento → **Metadatos** | **Exportar JSON** del historial de procesos. | Cada proceso del documento, con herramienta, modelo, versiones y huellas. |
| Consulta DB | Descargar JSON o CSV. | Incluye todas las filas que cumplen el filtro, en el orden elegido; no solo la página visible ni una copia de seguridad completa. |
| Lotes → Esquema propio | **Descargar CSV** desde **Ver resultados**. | Una fila por caso extraído, con su documento; los valores repetidos van separados por punto y coma. |
| Configuración → Copias | **Hacer una copia ahora** o copia automática. | Carpeta con la base de datos y todos los archivos de EntropIA. Es la única opción que permite recuperar todo. |

### 17.1. Preferencias de citas en Escritura

En **Escritura → Exportar**, elegí cómo aparecen las citas de los pasajes que insertaste desde tus documentos:

- **Nota al pie**.
- **Referencia breve**.
- **Comentario**.
- **Texto citado y nota**.

En todos los formatos de descarga (**Markdown**, **HTML** y **Word**), cada cita del corpus incluye el nombre de la colección y, al final del archivo (después de la bibliografía, si dejás activada **Incluir bibliografía** para las obras de Zotero citadas), se agrega la sección **Fuentes citadas** con los documentos del corpus citados (título, colección y páginas). Markdown no admite comentarios; EntropIA los convierte en notas al pie y te avisa. Si Word no puede conservar un elemento del formato elegido, la descarga se detiene y explica qué se perdería.

### 17.2. Diferencia entre exportar y respaldar

El archivo JSON de la colección, el texto de la colección, el CSV de una tabla, el GEXF de una red y los documentos descargados no guardan todos los archivos y datos necesarios para recuperar EntropIA: sirven para leer o compartir resultados. Para poder recuperar el trabajo completo, usá las [copias de seguridad](#copias-de-seguridad). La sincronización en la nube tampoco reemplaza esa copia: si borrás algo, el borrado también se sincroniza.

El JSON de colección puede incluir notas, tópicos, texto OCR y transcripciones, metadatos, anotaciones, layout, entidades, relaciones y resultados de IA. Las rutas o referencias a los archivos no son los PDF, imágenes ni audios. Revisá su contenido antes de compartirlo: puede contener información sensible del corpus.

<a id="copias-de-seguridad"></a>
### 17.3. Copias de seguridad

Una copia guarda la base de datos y todos los archivos de EntropIA (PDF, imágenes, audios, imágenes de los manuscritos, investigaciones) en una carpeta nueva llamada `entropia-backup-<fecha y hora>`. Se configura en **Configuración → Copias**:

1. En **Carpeta de las copias**, pulsá **Elegir carpeta**. Conviene que esté en otro disco, un pendrive o una carpeta que tu organización respalde. No puede estar dentro de la carpeta de datos de EntropIA.
2. En **Copia automática**, elegí **Nunca**, **Todos los días** o **Una vez por semana**.
3. En **Copias a guardar**, indicá cuántas conservar (entre 1 y 100; 5 de forma predeterminada). Las más viejas se borran solas.
4. Para hacer una en el momento, pulsá **Hacer una copia ahora**. Al terminar se muestra **Copia guardada en** y la ruta; **Última copia** indica la fecha de la más reciente.

Las copias automáticas se hacen mientras EntropIA está abierta: la aplicación comprueba cada hora si corresponde una. Si la carpeta no está disponible —por ejemplo, un disco desconectado—, la copia falla y se reintenta en la próxima comprobación. Una copia interrumpida no cuenta como copia: queda descartada.

**Qué no incluye.** Las claves de los proveedores y la sesión de sincronización, que viven en el almacén de credenciales del sistema; tus archivos originales fuera de EntropIA; y, en Pro, los modelos de IA, que se descargan de nuevo.

**Recuperar una copia.** No hay un botón de restauración: se copia de vuelta a mano.

1. Cerrá EntropIA.
2. Abrí la carpeta de datos: en Windows, `%APPDATA%\com.entropia.shared`; en macOS, `~/Library/Application Support/com.entropia.shared`; en Linux, `~/.local/share/com.entropia.shared`. Con las versiones de Microsoft Store, si no la encontrás ahí, buscala en `%LOCALAPPDATA%\Packages\CONICET.EntropIALite_…\LocalCache\Roaming\com.entropia.shared` (o `CONICET.EntropIAPro_…` en Pro): Windows guarda allí los datos de las aplicaciones de la Store.
3. Mové su contenido actual a otro lugar, por si lo necesitás.
4. Copiá dentro todo el contenido de la carpeta `entropia-backup-…` elegida.
5. Abrí EntropIA y comprobá tus colecciones. Volvé a cargar las claves si cambiaste de equipo.

Si usás sincronización, al volver a abrir EntropIA la copia recuperada se sincroniza con tu cuenta. Pedí ayuda antes de recuperar una copia vieja en un equipo sincronizado.

---

<a id="capitulo-18-ejemplos-paso-a-paso"></a>
## Capítulo 18. Ejemplos paso a paso

### 18.1. Tengo un PDF escaneado y quiero buscar su contenido

![Caso: PDF escaneado, OCRH, revisión y búsqueda.](images/07-caso-pdf-escaneado.svg)

1. Creá o elegí una colección y pulsá **Importar documento**.
2. Abrí el PDF y elegí su primera página.
3. En **Texto**, ejecutá **OCRL** u **OCRH**. OCRL corre en tu equipo; OCRH necesita GLM-OCR configurado y conexión en Lite, y en Pro puede ser local.
4. Compará el texto con la imagen; corregí nombres o cifras mal leídos. Si falta un párrafo entero o el final de uno, abrí **Layout** y [corregí esa caja](#corregir-cajas) en vez de escribirlo a mano.
5. Buscá una palabra en **Búsquedas** o en la barra superior. Si no aparece, usá **Análisis → INDEX** y repetí la búsqueda.

### 18.2. Tengo fotografías de documentos de archivo

![Caso: ordenar e importar fotografías de archivo.](images/08-caso-fotografias.svg)

1. Conservá originales y usá nombres que indiquen fondo, fecha o número de pieza.
2. Importá las imágenes a la colección. Cada foto será un documento separado.
3. Abrí cada foto; si hace falta, orientá o recortá una copia para facilitar la lectura.
4. En **Texto**, ejecutá OCRH sobre PNG/JPG, revisá el resultado y agregá un tópico o nota de procedencia.
5. Usá la búsqueda para localizar palabras y abrí cada coincidencia en su imagen original.

### 18.3. Quiero encontrar un tema en muchos documentos

![Caso: preparar textos y localizar términos en varios documentos.](images/09-caso-buscar-tema.svg)

1. Reuní las fuentes de trabajo en una o más colecciones.
2. Obtené el texto que falte y corregí errores que afecten la búsqueda.
3. Buscá términos concretos desde la barra superior o **Búsquedas**; verificá cada resultado y su colección.
4. Para preguntar sobre fuentes, configurá OpenRouter y abrí **Chat de investigación**. Para un informe con alcance por colecciones, usá **Profundizar con el Agente** o **Agente de investigación** en la barra superior. Revisá la pregunta, elegí colecciones con fragmentos, pulsá **Investigar** y completá las aclaraciones y la aprobación del plan.
5. Guardá pasajes relevantes como notas con referencia a la fuente.

### 18.4. Quiero resumir y analizar varios documentos

![Caso: preparar texto, analizar cada fuente y registrar hallazgos.](images/10-caso-analisis-documentos.svg)

1. Importá las fuentes y obtené el texto de cada documento que lo necesite.
2. Abrí cada documento y seleccioná la página o archivo con texto. Usá **OCRR/Resumen** para resumirlo, **NER** para proponer nombres de personas o lugares o **TRIPLET** para sugerir relaciones, como quién hizo qué. Para muchos documentos, **Entidades**, **Tripletes**, **Corrección OCR** y **Resúmenes** también corren por lote: los resúmenes quedan página por página, no como un resumen general de la colección. Revisá el alcance de la salida.
3. Contrastá cada salida con su texto original; usá **Análisis textual** en la colección para observar frecuencias de palabras y **Frases** para expresiones recurrentes.
4. Registrá coincidencias y diferencias en notas, citando qué documento las respalda.

### 18.5. Quiero redactar un texto académico a partir de mis documentos

![Caso: crear manuscrito, consultar fuentes, citar y exportar.](images/11-caso-escritura-academica.svg)

1. Prepará el texto de las fuentes. En **Escritura**, creá un **Documento nuevo**, escribí el título y confirmalo.
2. Ubicá el cursor, abrí **Corpus**, buscá y abrí un resultado, elegí archivo/página y seleccioná el pasaje. Pulsá **Insertar como cita**.
3. Si usás Zotero, abrilo con la comunicación local habilitada. En la pestaña **Zotero** del manuscrito, encontrá la obra, pulsá **Citar** y completá **Ajustar la cita → Listo**.
4. Redactá el argumento y verificá citas, páginas y bibliografía. Opcionalmente seleccioná un párrafo y usá **Agente → Claridad**; esa asistencia requiere OpenRouter e Internet.
5. En **Exportar**, configurá **Citas del corpus** e **Incluir bibliografía**. Después usá **Descargar** en la barra del manuscrito, elegí Markdown, HTML o Word y la ubicación. Revisá el archivo y cualquier aviso de exportación.

### 18.6. Quiero tomar notas y usarlas más tarde al escribir

![Caso: anotar la fuente y recuperar la nota en Escritura.](images/12-caso-notas-escritura.svg)

1. Abrí el documento o página y creá una nota en **Notas**; agregá un tópico si ayuda a clasificarla.
2. Abrí **Escritura**, creá o abrí un manuscrito y ubicá el cursor. En el panel, elegí **Notas**, buscá palabras de la nota o el título del documento de origen y abrí el resultado.
3. Elegí **Insertar como texto** para copiar su contenido o **Insertar como vínculo** para conservar un enlace.
4. Incorporá la nota al borrador y volvé a la fuente antes de convertirla en una cita o afirmación.

El vínculo conserva una instantánea y permite volver a consultar la nota; no actualiza automáticamente el texto del manuscrito.

### 18.7. Tengo una entrevista y quiero transcribirla

1. Conservá el audio original y comprobá que tenés autorización para enviarlo al servicio de transcripción.
2. En Lite, configurá **AssemblyAI** en **APIs remotas**, probá la conexión y guardá, y elegí si necesitás identificar intervenciones de hablantes. En Pro podés elegir **Modo STT → Local** en **Configuración → Motores** para que el audio no salga del equipo (y **Detectar hablantes**).
3. Importá el audio en una colección, abrilo y escuchá un fragmento para comprobar el archivo.
4. En **Texto**, pulsá **STT** y esperá el resultado. Importar o reproducir no inicia la transcripción.
5. Escuchá de nuevo los pasajes que vas a citar; corregí nombres, fechas y atribuciones. Si hay etiquetas de hablantes, usá **Renombrar hablantes**. Anotá en una nota los tramos dudosos.
6. Seleccioná y copiá la transcripción desde su campo editable a un archivo propio. No hay menú **Descargar** para audio; conservá también el original.

### 18.8. Quiero comprobar un informe antes de usarlo

1. En **Investigar**, definí una pregunta acotada y seleccioná las colecciones pertinentes.
2. Respondé las aclaraciones y revisá las búsquedas propuestas antes de aprobarlas.
3. Cuando aparezca el informe, leé la tabla de cobertura: distinguí materiales con fragmentos de materiales sin procesar.
4. Abrí una cita `[n]`, leé su pasaje y usá **Abrir el documento** para contrastarlo con la fuente.
5. Revisá especialmente las afirmaciones generales: ni la cantidad de documentos importados ni la presencia de una cita garantizan que toda la evidencia esté cubierta.
6. Exportá el informe revisado. Para desarrollar un manuscrito, trabajá en **Escritura** y verificá allí las citas; no confundas la descarga del informe con el guardado de un manuscrito.

### 18.9. Quiero traer un libro digitalizado de Internet Archive

1. Abrí la colección de destino y pulsá **Importar desde Internet Archive** (o **Inicio → Importar → Desde Internet Archive**).
2. En **Buscar**, escribí el título o el autor y pulsá **Buscar en el archivo**. Si ya tenés la dirección, usá **Enlace**.
3. Pulsá **Ver archivos**, marcá el PDF que te interesa —el **original** suele ser el escaneo completo— y pulsá **Continuar**.
4. Confirmá el **Destino**, pulsá **Preparar importación**, revisá duplicados y tamaño, y pulsá **Iniciar importación**.
5. Cuando termine, abrí el documento y procesá una página con **OCRH** antes de lanzar un lote para todo el libro.

### 18.10. Quiero buscar un tema en mi biblioteca de Zotero y citar la página

1. Abrí Zotero. En **Escritura → Zotero**, elegí la biblioteca y pulsá **Sincronizar biblioteca**. Esperá a que el avance termine o, al menos, avance bastante.
2. Con un manuscrito abierto, pasá a la pestaña **Obras** y buscá el tema en **Consulta**.
3. En **Pasajes**, usá **Abrir pasaje** para leer el fragmento en su contexto y comprobar la página.
4. Ubicá el cursor y pulsá **Citar pasaje**: la cita de Zotero se inserta con esa página. Revisala en **Ajustar la cita**.
5. Para preguntar sobre esas obras, abrí el **Chat de investigación** con **Buscar en → Biblioteca** o **Ambos**.

### 18.11. Algo falló y no sé qué hacer

1. Anotá qué estabas haciendo y el mensaje que viste.
2. Pulsá la burbuja de **ayuda** de la barra inferior.
3. Marcá **Diagnóstico** y, si querés, pulsá **Ver input** para revisar el texto exacto.
4. Escribí qué pasó, por ejemplo «Falló la transcripción de una entrevista» y pulsá **Enviar**.
5. Seguí los pasos de la respuesta y abrí **Fuentes y pasos** para ver de qué sección del manual salieron. Si la ayuda propone hacer algo por vos, revisá el cuadro **La ayuda pide aprobación** antes de pulsar **Aprobar**.

### 18.12. Quiero que Claude Code (u otro asistente) trabaje con mi archivo

1. Instalá el asistente en tu computadora y comprobá que funciona por su cuenta.
2. En EntropIA, abrí **Configuración → Asistentes** y activá **Permitir asistentes externos**.
3. En **Conectar un asistente**, pulsá el botón de tu asistente (por ejemplo **Claude Code**). Si no está en la lista, escribí su nombre y usá **Copiar instrucción para cualquier asistente**, y pegala en su chat.
4. Reiniciá el asistente y pedile «Mostrame el estado de EntropIA»: tiene que responder con la versión y la cantidad de colecciones.
5. Si querés que también prepare lotes, marcá **Preparar procesamiento y editar el corpus** debajo de su nombre; para que pueda pedir procesamiento pago, **Pedir procesamiento pago**. Cada gasto, importación, reemplazo de texto o borrado lo vas a aprobar en un cuadro de EntropIA.
6. Cuando ya no lo uses, pulsá **Revocar**.

---

<a id="capitulo-19-que-hago-si"></a>
## Capítulo 19. ¿Qué hago si…?

![Pasos generales: revisar archivo, conexión, configuración y error.](images/13-si-no-funciona.svg)

| Problema | Qué revisar |
|---|---|
| No aparece texto después de importar | La importación no reconoce texto automáticamente (solo guarda el texto nativo de los PDF digitales). Abrí **Texto** y usá **OCRH** para una imagen o PDF compatible, o **STT** para pasar el audio a texto. |
| El reconocimiento de texto produjo errores | Compará el resultado con la imagen y corregí lo necesario. Para fotos, usá PNG/JPG y revisá que la imagen no esté borrosa, inclinada u oscura. |
| OCRH no está disponible o da error | En Lite, OCRH necesita Internet; **OCRL** no. Revisá GLM-OCR en **Configuración → APIs remotas**, probá la conexión y guardá los cambios. En Pro, revisá el **Modo OCRH** en **Configuración → Motores** y el motor local elegido. |
| No encuentro un documento | Abrí la colección correcta, limpiá los filtros y buscá por nombre en **Buscar documentos...** o usá la búsqueda superior. |
| Una búsqueda no devuelve resultados | Comprobá que se haya reconocido el texto de la página correcta. En **Análisis**, pulsá **INDEX** para prepararlo y probá una palabra más breve o escrita de otra manera. |
| **Páginas similares** no muestra resultados | Comprobá que la página o archivo tenga texto y que **EMBED** haya terminado. En Lite, revisá la conexión con OpenRouter; en Pro, el motor de embeddings elegido. |
| Falla una operación de IA | Revisá la conexión y la clave de acceso del servicio correspondiente. Leé el mensaje antes de repetir la operación. |
| No hay un modelo disponible | En Lite, revisá qué modelo está seleccionado en OpenRouter y si está disponible para tu cuenta. En Pro, revisá también el **Modo LLM** en **Configuración → Motores** y que el modelo local esté descargado en **Modelos locales**. |
| No puedo procesar un archivo | Confirmá que el archivo se pueda abrir y esté en un formato admitido. Para reconocer texto, probá con una copia PNG/JPG o PDF compatible. |
| Un lote muestra un error | Abrí **Laboratorio → Lotes**, expandí la tarea y leé el mensaje. Corregí primero el problema y después volvé a intentarla. |
| No puedo sincronizar | Revisá el estado inferior, la conexión y la sesión. En **Configuración → Sincronización** y **Logs** podés leer más detalles; no borres datos como prueba. |
| Zotero no aparece en Escritura | Abrí Zotero y habilitá **Permitir que otras aplicaciones se comuniquen con Zotero** en **Editar → Configuración → Avanzado**. Después, volvé a **Escritura → Zotero** y usá **Actualizar** si está disponible. |
| Las anotaciones de la Biblioteca no llegan a Zotero | Leé el aviso del panel **Anotaciones**. Hace falta una clave de la Web API con permiso de escritura en la biblioteca personal (**Configuración → APIs remotas → Zotero → Verificar clave**), de la misma cuenta que tenés abierta en Zotero; en los grupos no se puede anotar. Sin conexión quedan **Pendiente**; pulsá **Sincronizar con Zotero** cuando vuelva. Ver [12.7](#anotaciones-zotero). |
| Un asistente externo no se conecta | EntropIA tiene que estar abierta y **Configuración → Asistentes → Permitir asistentes externos**, activado. Probá el conector con `--check`. Si lo revocaste, conectalo de nuevo (con el botón de un clic o reemplazando su entrada con la línea nueva, sin agregar otra). La tabla de [13.4](#asistentes-externos) explica cada mensaje del conector. En Windows, un antivirus puede demorar el arranque del conector. |
| Al OCR le falta un párrafo o el final de un bloque | En **Layout**, seleccioná ese bloque y usá **Corregir caja**: estirá la caja o dibujá una nueva y pulsá **Reconocer texto de la caja** ([5.5](#corregir-cajas)). No hace falta repetir el OCR de toda la página. |
| La investigación se detuvo por un error | Leé el mensaje que muestra y pulsá **Reintentar** cuando el problema se haya resuelto, por ejemplo la clave o el crédito de OpenRouter ([10.2](#capitulo-10-investigacion)). |
| Quiero saber qué se le hizo a un documento | Abrí **Metadatos → Historial de procesos**: muestra cada proceso con su herramienta, modelo y versiones, y se exporta en JSON ([5.5](#historial-de-procesos)). |
| Escritura no guardó un cambio | Esperá el estado **Guardado**. Si aparece **Error de guardado**, pulsá **Reintentar** si está disponible y copiá el texto importante antes de cerrar. |
| Quiero volver a una versión anterior de un manuscrito | Pulsá **Historial de versiones** en la barra del manuscrito, elegí la versión y **Restaurar esta versión** (o **Restaurar solo este apartado**). Lo que tenías queda guardado como otra versión. Ver [11.3](#historial-de-versiones). |
| No puedo abrir otra pestaña | El máximo es 4. Cerrá una con **Cerrar pestaña** y volvé a pulsar **Abrir nueva pestaña**. |
| No veo el explorador en vista dividida | No queda fijo a la izquierda. En el panel activo, pulsá **Abrir explorador de documentos**. Esc lo cierra. |
| Escritura aparece en otra pestaña | Solo puede estar abierta en una. Elegí esa pestaña o pulsá **Ir a esa pestaña**. |
| **Inicio → Escribir** no creó otro manuscrito | Si el abierto sigue vacío y con título predeterminado, ese acceso lo reutiliza. Para crear otro, usá **Documento nuevo** desde la lista de Escritura. |
| No encuentro los controles de tema, idioma o zoom | Están en **Configuración → Apariencia**. El zoom del visor de una imagen es independiente del zoom de interfaz. |
| Inicio muestra muchos documentos pero poco texto procesado | Importar no genera OCR/STT. Revisá **Estado del corpus**, procesá una muestra y luego usá lotes para el material compatible. |
| Pulsé Recuperar y se abrió el Chat | **Recuperar** inicia una consulta nueva sobre el corpus; no recupera una copia de seguridad ni archivos eliminados. |
| La investigación no cubre todas mis fuentes | Revisá el alcance y la tabla de cobertura del informe. Un documento sin fragmentos no aporta evidencia textual; procesalo antes de repetir la investigación. |
| La imagen del manual se ve pequeña | Pulsala para abrirla a tamaño completo en otra pestaña. El texto de cada capítulo explica también los pasos sin depender de la captura. |
| Vista dividida está deshabilitada o desapareció un lado | Ampliá la ventana. Cada panel necesita al menos 640 píxeles (unos 1290 en total); con poco ancho solo se muestra la pestaña activa. |
| No encuentro Descargar en una transcripción | Ese menú solo existe para OCR de imágenes/PDF en **Texto extraído** sobre el visor. Copiá manualmente el campo de transcripción. |
| OCRC cambió mi texto sin preguntarme | Aplica la corrección al terminar. Revisala y, si hace falta, usá **Texto extraído → Restaurar OCR original**, conservando antes los cambios manuales. |
| Una búsqueda devuelve otra grafía | Puede incluir variantes aproximadas. Abrí el documento y verificá el término; no es una prueba de equivalencia semántica. |
| Me registré en la nube pero no sincroniza | Después de **Registrar cuenta**, tenés que **Iniciar sesión**. |
| Guardar cambios falla después de pegar una clave | Revisá el mensaje y la pestaña señalada; también se validan Prompts, Model Params y RAG Params. |
| **Analizar selección** está deshabilitado en Lotes | Elegí al menos una colección y una operación. En Lite, si marcaste Embeddings, Entidades, Tripletes, Corrección OCR, Resúmenes o un esquema, primero guardá la clave de OpenRouter (en Pro se exige solo para operaciones en modo remoto y para **Corrección OCR** por lotes). |
| La lista de modelos está vacía o pide ir a Configuración | La lista se carga con la clave de OpenRouter guardada. Cargala en **Configuración → APIs remotas** y volvé a abrir la pantalla. |
| OpenRouter se quedó sin crédito o no responde | Revisá tu cuenta de OpenRouter. Si configuraste el respaldo de **Vercel AI Gateway**, la corrección, los resúmenes, entidades, tripletes, esquemas y el Chat siguen por Vercel; Investigar, el Agente de Escritura y los embeddings no. |
| Un PDF de Internet Archive dice restringido, cifrado o privado | Internet Archive no permite descargarlo. Buscá otra edición o un archivo derivado que sí esté disponible. |
| Se cortó una importación de Internet Archive | Abrí de nuevo el diálogo de Internet Archive y usá **Importaciones en curso → Retomar importación** (o, para una cola de toda una búsqueda, **Continuar la cola**). |
| La Biblioteca está vacía | Todavía no sincronizaste ninguna biblioteca. Abrí Zotero y, en **Escritura → Zotero**, pulsá **Sincronizar biblioteca**. |
| La sincronización de la Biblioteca está en pausa o en espera | **En pausa:** Zotero no responde o su comunicación local está apagada; se reintenta sola. **En espera:** falta configurar OpenRouter o GLM-OCR, o descargar el paquete de OCRL; el mensaje indica cuál. |
| El Chat dice que no buscó en la Biblioteca | No hay bibliotecas elegidas sincronizadas, el indexado no terminó o no se pudo calcular la consulta con el proveedor de embeddings. Leé el aviso y revisá **Configuración → APIs remotas → OpenRouter**. |
| **Relaciones 3D** no muestra nada | La colección todavía no tiene tripletas. Extraelas con **TRIPLET** o con un lote de **Tripletes**. |
| La copia de seguridad falla | Comprobá que la carpeta elegida exista y tenga espacio (por ejemplo, que el disco esté conectado). Si hay otra copia en curso, esperá a que termine. |
| Al cerrar aparece **Optimizando el archivo…** | EntropIA recupera espacio en disco de su base. No apagues el equipo: la ventana se cierra sola al terminar. |
| No sé cómo hacer algo y no lo encuentro en el manual | Abrí la [ayuda](#ayuda-en-la-app) con la burbuja de la barra inferior y preguntale. Para un error, marcá **Diagnóstico**. |
| La ayuda solo responde preguntas frecuentes | Le falta la clave de OpenRouter o la cuenta no tiene crédito. Cargala en **Configuración → APIs remotas → OpenRouter** ([13.5](#ayuda-en-la-app)). |
| El botón de tu asistente en **Conectar un asistente** (por ejemplo **Claude Code**) dice que no lo encuentra o no responde | Usá **o copiá el comando** y pegá la línea a mano, o **Copiar instrucción para cualquier asistente**. Comprobá la conexión con `--check` ([13.4](#asistentes-externos)). |
| Mi asistente no es Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot ni Cursor | Usá **Copiar instrucción para cualquier asistente** y pegala en su chat ([13.4](#asistentes-externos)). |
| Un aviso dice que el layout o el texto corresponden a **otra versión de la imagen** | Pulsá **Volver a correr el layout** o **Volver a correr el OCR**, o elegí la versión correcta en **Metadatos → Versiones de la imagen**. Para muchos documentos, usá **Configuración → Mantenimiento** ([16.6](#mantenimiento)). |
| Al volver a hacer OCR o a transcribir, EntropIA pregunta si continuar | En OCR, la página tiene correcciones hechas a mano que se van a reemplazar; en audio, **Transcribir de nuevo** confirma siempre que ya exista una transcripción (conservando hasta 10 **Versiones anteriores** locales). Cancelá si no querés reemplazarla. Los lotes nunca pisan un texto corregido a mano. |
| Un nombre aparece escrito de varias formas en las entidades o en el grafo | Unilas con **Es la misma entidad que…** o desde **Laboratorio → Alias** ([8.2](#alias-de-entidades)). |
| Un PDF digital ya tiene texto sin haber hecho OCR | Es su texto nativo, guardado al importar. Si está roto o ilegible, pulsá **OCRH** para reconocer la página. |
| El lote de OCR se saltea páginas de PDF | Son páginas con texto nativo. Marcá **Incluir texto nativo** si querés reconocerlas igual. |
| **Relaciones 3D** dice que oculta nombres | Un máximo o un umbral de **Parámetros → Relaciones 3D** los deja afuera. Bajá los umbrales o usá **Agregar todas sus relaciones a la red** en un nombre. |
| (Pro) Un motor local no funciona o dice que faltan modelos | Revisá el modo elegido en **Configuración → Motores**, la tarjeta del modelo en **Configuración → Modelos locales** (**Descargar modelos**) y la pestaña **Dependencias de IA** (**Preparar EntropIA Pro** o **Reparar runtime**). GLM-OCR local y PaddleOCR-VL 1.6 GGUF en GPU necesitan al menos 4 GB de VRAM (NVIDIA, AMD, Intel o Apple); en **Automático** sin GPU compatible se usa PaddleOCR-VL en CPU. Si cambiaste de placa, volvé a tocar **Descargar llama-server**: baja la compilación de la placa nueva. |
| (Pro) La primera descarga de la base de IA no avanza | Comprobá la conexión; el aviso permite pausar y reintentar. Si dice que la versión no tiene base publicada, esperá la actualización o usá los modos remotos mientras tanto. |
| Configuré un servidor OpenAI-compatible y la IA da error | El mensaje nombra al servidor: comprobá que esté corriendo, que la dirección termine en la base de la API (por ejemplo `/v1`) y que el **Modelo** elegido salga de su lista (`GET <base>/v1/models`). Si avisa que no está en el catálogo o que no se pudo cargar, elegí otro de la lista. Vaciá el campo para volver a OpenRouter. |

Antes de recurrir a ayuda, anotá el nombre de la pantalla, el paso, el mensaje exacto, el formato del archivo y la versión que aparece en la barra inferior. No compartas claves de proveedor ni documentos sensibles en capturas.

---

<a id="capitulo-20-consejos-y-buenas-practicas"></a>
## Capítulo 20. Consejos y buenas prácticas

> **Consejo**
>
> Nombrá colecciones y archivos con palabras que usarías para volver a encontrarlos. Guardá título, fecha y procedencia también en una nota cuando sean relevantes.

> **Consejo**
>
> Probá OCR en una página antes de procesar un lote grande. Corregí errores claros y conservá la imagen o PDF para revisar el resultado.

> **Consejo**
>
> Activá una [copia de seguridad](#copias-de-seguridad) automática en una carpeta de otro disco. Es la única forma de recuperar colecciones, archivos y manuscritos después de un borrado o una falla del equipo.

> **Importante**
>
> En Lite, OCRH, transcripción, Chat y muchas acciones de IA envían contenido al proveedor externo que realiza la tarea. En Pro, elegí los modos **Local** para que el contenido no salga del equipo; Investigar y el agente de Escritura usan servicios remotos en las dos variantes, y el chat de ayuda también, salvo en Pro con el **Modo LLM** en **Local**. Sincronizar una biblioteca de Zotero en la Biblioteca también envía el texto de sus obras a OpenRouter y, en Lite con OCRH, las páginas escaneadas a GLM-OCR. La sincronización envía datos al servicio de nube solo cuando configurás una cuenta y la activás. Revisá las condiciones del proveedor antes de usar material confidencial.

> **Importante**
>
> Una coincidencia de búsqueda, una comparación automática o una respuesta de la aplicación son pistas. Contrastá siempre el pasaje, la página y la referencia con el material original.

> **Atención**
>
> Eliminar una colección o un documento puede borrar sus datos y archivos asociados. Si eliminás una página o archivo citado, el pasaje guardado puede dejar de abrir la fuente. El archivo JSON de la colección no permite reconstruirla; solo una copia de seguridad hecha antes del borrado permite recuperarla.

> **Atención**
>
> Los documentos creados en **Escritura** se sincronizan entre dispositivos solo si la sincronización está activa. Sin ella, guardá una copia en una carpeta segura antes de cambiar de equipo. Al eliminar un manuscrito, pasa a la **Papelera** con su contenido y su historial, y podés recuperarlo con **Restaurar**; solo el borrado definitivo desde la Papelera es irreversible.

---

<a id="capitulo-21-glosario"></a>
## Capítulo 21. Glosario

- **Asset:** palabra que aparece en algunos controles para referirse a una página o archivo dentro de un documento.
- **Búsqueda FTS:** búsqueda léxica de términos, con posibles variantes ortográficas próximas; no busca por significado.
- **Búsqueda aproximada:** amplía coincidencias a grafías parecidas; no demuestra que las palabras sean equivalentes.
- **Texto nativo de PDF:** texto digital que el archivo ya contiene, distinto del reconocimiento de una imagen escaneada.
- **Lote:** conjunto de tareas de OCR, embeddings, entidades, tripletes, corrección OCR, resúmenes o un esquema propio sobre varias colecciones, con estado, avance, prioridad y recuperación.
- **Caja del layout:** zona de la página que el OCR reconoce como una unidad (un título, un párrafo, una tabla). Si queda corta o falta, se corrige en **Layout → Corregir caja**.
- **Historial de procesos:** registro, en **Metadatos**, de cada proceso que sufrió un documento, con su herramienta, modelo, versiones, parámetros y las huellas SHA-256 de entrada y salida.
- **Huella SHA-256:** código que resume un archivo o un texto; si cambia un solo carácter, cambia la huella. Sirve para comprobar que algo es exactamente lo mismo.
- **Asistente externo:** programa de IA instalado en tu computadora (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor u otro compatible con MCP) que, si lo permitís en **Configuración → Asistentes**, consulta tu archivo a través de MCP.
- **Alias:** forma alternativa de un nombre unida a su nombre canónico en todo el archivo, sin cambiar las menciones.
- **Chat de ayuda:** asistente de la burbuja de la barra inferior que responde cómo usar EntropIA a partir de este manual y puede hacer acciones con tu aprobación.
- **Conector:** programa `entropia-agent-connector` (o `entropia-pro-agent-connector`) que se instala con EntropIA y comunica a un asistente externo con la aplicación abierta.
- **Contexto para la IA:** descripción de una colección que leen el Chat, Investigar, la corrección y el agente de Escritura.
- **Diagnóstico:** resumen de la configuración y de los últimos errores, sin claves ni contenido de documentos, que la ayuda envía solo si marcás **Diagnóstico**.
- **G² (log-verosimilitud):** medida de cuánto más de lo esperable aparecen juntas dos palabras; la usa **Frases → Palabras asociadas**.
- **GEXF:** formato de archivo de redes que abre Gephi; lo genera Relaciones 3D.
- **Lite / Pro:** las dos variantes de EntropIA; Lite usa IA por Internet y Pro suma motores locales.
- **Anotación de Zotero:** resaltado, subrayado, nota, área o texto sobre un PDF de la Biblioteca; se guarda en Zotero y se sincroniza en los dos sentidos.
- **Biblioteca:** sección con las obras de las bibliotecas de Zotero sincronizadas en EntropIA. Sus fichas se editan en Zotero, no en EntropIA; solo sus PDF admiten anotaciones. No viaja con la sincronización.
- **MCP (Model Context Protocol):** protocolo con el que un asistente externo pide datos a EntropIA; aquí funciona solo dentro de esta computadora.
- **Copia de seguridad:** carpeta `entropia-backup-…` con la base de datos y los archivos de EntropIA; permite recuperar todo copiándola de vuelta.
- **Colección:** grupo de documentos reunidos para un tema o proyecto.
- **Corpus:** conjunto de documentos y colecciones que reunís para trabajar.
- **Embedding:** forma de representar el texto para sugerir páginas o documentos que tratan temas parecidos.
- **Entidad:** nombre o dato identificado en un texto, como una persona, un lugar o una fecha.
- **Esquema propio:** lista de campos que definís para que un lote arme una tabla con los datos de cada documento.
- **Flujo guardado:** combinación de operaciones de lote guardada con un nombre.
- **Historial de versiones:** estados anteriores de un manuscrito que Escritura conserva para leerlos o restaurarlos.
- **Internet Archive:** biblioteca digital pública (archive.org) desde la que se pueden importar PDF e imágenes.
- **Ítem:** palabra que algunos mensajes de EntropIA usan para referirse a un documento.
- **Layout:** herramienta que marca zonas de una página, como títulos, párrafos, tablas o figuras.
- **Metadatos:** datos que describen un archivo o documento.
- **Modelo de IA:** servicio que propone texto, resúmenes o análisis a partir de una instrucción y material relacionado.
- **OCR:** reconocimiento de palabras visibles en imágenes o PDF escaneados.
- **Obra:** cada referencia de Zotero sincronizada en la Biblioteca, con sus adjuntos y su texto.
- **OpenRouter:** servicio por Internet que Lite usa para las tareas de texto y análisis, y Pro como opción o respaldo.
- **Servidor OpenAI-compatible:** servidor propio (vLLM, Ollama…) que puede reemplazar a OpenRouter para generar texto.
- **Texto nativo:** texto digital que ya trae un PDF; se guarda al importar.
- **Versión de una imagen:** archivo que deja cada edición del visor; se elige cuál mostrar en **Metadatos**.
- **Modo local / Automático (Pro):** ajuste que decide si una tarea corre en el equipo, en un servicio remoto o en uno con respaldo del otro.
- **Pasaje:** fragmento del texto de una obra que la búsqueda o el Chat muestran con su página o párrafo.
- **RAG / recuperación:** opción para que el Chat consulte pasajes de tus documentos o de la Biblioteca antes de responder.
- **Relaciones 3D:** grafo que dibuja las tripletas de una colección.
- **Corpus procesado:** parte del archivo que ya tiene texto o representaciones preparadas. No equivale a todas las fuentes importadas ni garantiza cobertura temática.
- **API Key / clave de acceso:** credencial personal de un proveedor remoto; no debe compartirse.
- **Identificación de hablantes:** separación automática de intervenciones de audio; requiere revisar quién habla realmente.
- **STT:** conversión de voz o audio a texto.
- **Tópico:** etiqueta que ayuda a clasificar documentos.
- **Tripleta:** forma de registrar una relación; por ejemplo, quién realizó una acción.
- **Vercel AI Gateway:** servicio opcional que EntropIA usa como respaldo de algunas tareas de texto cuando OpenRouter falla.
- **Vista dividida:** dos pestañas visibles al mismo tiempo.
- **Pestaña:** pantalla de trabajo independiente. EntropIA permite hasta cuatro.

---

<a id="anexo-a-algoritmos-de-busqueda"></a>
## Anexo A. Algoritmos de búsqueda

Este anexo explica cómo trabaja por dentro cada buscador de EntropIA, en Lite y en Pro. No hace falta leerlo para usar la aplicación: sirve para entender por qué una búsqueda devuelve lo que devuelve, en qué orden y qué no puede encontrar. Para elegir qué buscador usar, empezá por la tabla del [capítulo 7](#capitulo-7-buscar-informacion).

### A.1. Mapa de los buscadores

EntropIA combina cuatro técnicas. Cada buscador usa una o varias:

| Técnica | Qué compara | Fortaleza | Límite |
|---|---|---|---|
| **Léxica (FTS5 con BM25)** | Las palabras escritas, sin mayúsculas ni acentos. | Rápida, local y exacta: encuentra el término que escribiste. | No reconoce sinónimos ni paráfrasis. |
| **Aproximada (variantes)** | Palabras del índice que difieren en una o dos letras. | Recupera errores de OCR y de tipeo. | Puede traer una palabra distinta parecida; por eso se marca. |
| **Semántica (embeddings)** | Representaciones numéricas del significado del texto. | Encuentra contenido parecido aunque use otras palabras. | Necesita material preparado (y, en Lite, Internet); la semejanza no es una prueba. |
| **Híbrida (fusión y reordenamiento)** | Las listas léxica y semántica combinadas y, en el Chat, reordenadas por un modelo. | Reúne lo mejor de ambas. | Depende de los motores o proveedores; si fallan, la búsqueda se degrada y lo avisa. |

| Buscador | Técnicas | Orden de los resultados |
|---|---|---|
| **Buscar colecciones...** | Coincidencia de texto en el nombre. | El de la lista de colecciones. |
| **Buscar documentos...** (colección abierta) | Léxica + aproximada; respaldo por título y metadatos. | El de la colección (carpeta de importación y título). |
| **Búsqueda superior** | Léxica + aproximada sobre todo el corpus; semántica e híbrida sobre la Biblioteca. | Documentos por relevancia BM25 (solo el respaldo por título y metadatos ordena alfabéticamente por título); obras por relevancia. |
| **Búsquedas → Buscar por texto similar (FTS)** | Léxica + aproximada. | Relevancia BM25; las aproximadas al final. |
| **Páginas similares** | Semántica. | Mayor semejanza primero. |
| **Escritura → Corpus** | Léxica + aproximada, solo documentos con texto. | Relevancia BM25; las aproximadas al final. |
| **Biblioteca → Buscar obras** y **Escritura → Obras** | Híbrida sobre fichas y pasajes de Zotero. | Fusión por rango. |
| **Notas** | Coincidencia de palabras con tolerancia a errores. | Exactas primero, luego aproximadas. |
| **Chat de investigación** | Híbrida + reordenamiento por modelo. | Relevancia según el reordenador. |
| **Investigar** | Híbrida + reordenamiento, paso a paso. | La decide el agente en cada paso. |
| **Chat de ayuda** | Índice FTS5 propio, con trigramas, sobre este manual, el mapa de pantallas y las preguntas frecuentes. | Relevancia; lo consulta solo cuando la pregunta lo necesita. |

<a id="anexo-a-indice-lexico"></a>
### A.2. El índice de texto completo

Casi todos los buscadores parten del mismo índice local, construido con **SQLite FTS5**. Cada documento ocupa una fila con tres campos: **título**, **metadatos** y **texto** (el OCR, el texto nativo y las transcripciones de todas sus páginas, en orden). El índice se actualiza al obtener texto o al pulsar **Análisis → INDEX**.

Al indexar y al buscar, el texto pasa por el mismo tokenizador (`unicode61` con eliminación de diacríticos):

- **Mayúsculas y acentos no cuentan.** `Unión`, `union` y `UNION` son la misma palabra.
- **La puntuación separa palabras.** `Otiz-de-Zárate` se indexa como tres palabras, y la consulta se divide igual.
- **No hay raíces ni lematización.** `sindicato` no encuentra `sindicatos`, salvo que la búsqueda aproximada lo sugiera como variante.

Antes de consultar el índice, EntropIA limpia lo que escribiste: quita las palabras `AND`, `OR`, `NOT` y `NEAR`, convierte en espacios los signos `( ) " - * ^ : , . / \` y busca cada palabra restante por separado. Por eso las comillas no fuerzan una frase literal y no hay operadores booleanos: lo que escribís siempre se interpreta como una lista de palabras.

<a id="anexo-a-bm25"></a>
### A.3. Búsqueda léxica: estricta, relajada y respaldo

La búsqueda léxica sigue una escalera de tres peldaños y se queda en el primero que da resultados:

1. **Estricta.** El documento debe contener **todas** las palabras, en cualquier orden y en cualquiera de los tres campos.
2. **Relajada.** Si la estricta no encuentra nada y escribiste dos o más palabras, alcanza con que contenga **alguna**. Así una consulta larga, como el nombre completo de una institución, no queda vacía por una sola palabra ausente.
3. **Respaldo por título y metadatos** (solo en **Buscar documentos...** y en la búsqueda superior). Si ninguno de los anteriores encuentra nada, o el índice no está disponible, busca la frase completa, tal como la escribiste, dentro del título o de los metadatos.

Los resultados se ordenan con **BM25**, la fórmula de relevancia de FTS5. En términos simples, un documento sube cuando:

- contiene las palabras buscadas más veces;
- esas palabras son **raras** en el corpus (una palabra que aparece en pocos documentos pesa más que una que aparece en todos);
- el texto es más corto, porque la misma coincidencia en una página breve dice más que en un libro entero.

El orden BM25 se conserva en la **búsqueda superior**, en **Búsquedas → Buscar por texto similar (FTS)** y en **Escritura → Corpus**: la búsqueda superior devuelve hasta 20 documentos en el orden de relevancia BM25 de FTS5 (solo cuando cae al respaldo SQL `LIKE` por título y metadatos ordena alfabéticamente por título). **Buscar documentos...** filtra la colección y conserva su orden habitual (carpeta de importación y título), para que puedas recorrer los resultados página por página sin que cambien.

<a id="anexo-a-busqueda-aproximada"></a>
### A.4. Búsqueda aproximada: variantes de OCR y de tipeo

El OCR rara vez se equivoca siempre igual. Un nombre bien escrito en la fuente puede llegar al índice como `sindicato` cientos de veces y como `sindigato`, `sinicato` o `bindicato` unas pocas. Una búsqueda exacta pierde justamente esas páginas. La búsqueda aproximada las recupera en cuatro pasos:

1. **Solo palabras que existen en tu corpus.** Las variantes se toman del vocabulario del propio índice, con la cantidad de documentos que contiene cada palabra. Nunca se sugiere algo que ningún documento tenga, y los nombres propios que no figuran en un diccionario funcionan igual.
2. **Distancia de edición.** Se mide cuántas operaciones separan dos palabras: cambiar, agregar o quitar una letra, o intercambiar dos letras vecinas (distancia de Damerau-Levenshtein restringida). La tolerancia depende del largo:

   | Palabra buscada | Diferencias toleradas |
   |---|---|
   | Menos de 5 letras | Ninguna (`mar` y `mas` son palabras distintas). |
   | De 5 a 7 letras | Una. |
   | 8 letras o más | Dos. |
   | Con algún dígito | Ninguna: fechas, folios y signaturas solo sirven exactos. |

3. **La frecuencia decide.** Estar cerca no alcanza: `pescado` está a una letra de `pesado` y ambas son palabras reales. Lo que distingue una mala lectura de otra palabra es el peso:
   - una variante **al menos cuatro veces más rara** que la palabra buscada se toma como una mala lectura de ella;
   - una variante **al menos cuatro veces más frecuente** se toma como la corrección de lo que escribiste (por ejemplo, un error de tipeo). Se conserva solo la mejor;
   - si ambas son **raras** (menos de 10 documentos cada una), se conservan todas las grafías: un apellido escrito de tres maneras por distintas manos no tiene una forma «correcta» que las cuentas puedan revelar;
   - las palabras de peso parecido se dejan de lado, porque suelen ser palabras distintas o plurales.

   Cada palabra suma como máximo 8 variantes, ordenadas por cercanía y frecuencia.
4. **Siempre identificadas.** Los documentos que solo aparecen gracias a una variante se marcan con la palabra que realmente contienen, por ejemplo **Aproximado: sindigato**. En las listas ordenadas por relevancia se ubican **detrás** de todos los resultados exactos y, si la búsqueda exacta ya llena la lista, no se agregan. En **Buscar documentos...** se mezclan con los exactos dentro del orden de la colección, pero conservan la marca.

El interruptor **Incluir coincidencias aproximadas** es un único ajuste compartido: vale para **Buscar documentos...**, **Escritura → Corpus**, la búsqueda de Zotero en Escritura, los pasajes de la Biblioteca y la parte léxica del Chat. La búsqueda superior y **Búsquedas** del documento siempre incluyen variantes. Si la búsqueda aproximada falla por cualquier motivo, los resultados exactos se muestran igual.

> **Importante:** una coincidencia aproximada es una pista, no una equivalencia. Abrí el documento y comprobá que la palabra encontrada sea realmente la que buscabas.

<a id="anexo-a-busqueda-semantica"></a>
### A.5. Búsqueda semántica: embeddings y similitud coseno

Un **embedding** es una lista de números que resume de qué trata un texto. Textos con contenido parecido producen listas parecidas, aunque usen otras palabras. EntropIA genera los embeddings con el modelo **BGE-M3**: en Lite, por defecto, `baai/bge-m3` a través de OpenRouter; en Pro, también la versión local ONNX. Cada texto se convierte en un vector de **1024 dimensiones**. En Lite necesita Internet y una clave de OpenRouter, y solo funciona sobre el material al que le aplicaste **EMBED** (o un lote de embeddings).

La semejanza entre dos vectores se mide con la **similitud coseno**: compara la dirección de los dos vectores, no su longitud. Vale 1 cuando apuntan igual y baja a medida que el contenido se aleja.

**Páginas similares** funciona así:

1. Toma el embedding de la página o el archivo seleccionado.
2. Lo compara con los embeddings de otras páginas y archivos preparados, de cualquier colección, hasta un máximo de 2000 candidatos por consulta.
3. Ordena por similitud coseno y muestra los 5 más cercanos, con su porcentaje de semejanza y una vista previa del texto.

En archivos con más de 2000 páginas preparadas, parte del material queda fuera de cada comparación: si no aparece lo que esperabas, usá también la búsqueda léxica.

> **Importante:** un porcentaje alto indica que dos textos tratan temas parecidos, no que digan lo mismo ni que uno respalde al otro.

<a id="anexo-a-fusion-rrf"></a>
### A.6. Búsqueda híbrida: fusión por rango (RRF)

Las búsquedas híbridas ejecutan a la vez una búsqueda léxica y una semántica, y después combinan las dos listas. Los puntajes de cada una están en escalas que no se pueden comparar (BM25 por un lado, coseno por otro), así que EntropIA **no suma puntajes**: combina **posiciones**. La técnica se llama **Reciprocal Rank Fusion (RRF)**:

- cada resultado recibe, de cada lista donde aparece, `1 / (60 + posición)`;
- se suman los aportes de ambas listas;
- gana lo que aparece arriba en las dos, aunque no sea el primero en ninguna.

La constante 60 suaviza la diferencia entre posiciones vecinas: el primer puesto de una lista no aplasta a lo que ocupa un buen lugar en las dos. Si la parte semántica no está disponible (sin embeddings, sin Internet o con un error del proveedor), la búsqueda responde solo con la parte léxica y lo indica.

<a id="anexo-a-biblioteca"></a>
### A.7. Biblioteca y Obras de Zotero

La Biblioteca tiene dos niveles de búsqueda, ambos híbridos.

**Obras (fichas).** Cada obra sincronizada tiene un **perfil**: un texto armado solo con los datos del catálogo de Zotero (título, autores, año, tipo, publicación o editorial, resumen y etiquetas), nunca con los adjuntos. Así, una obra sin PDF se encuentra igual que una con texto completo. La búsqueda combina:

- una parte léxica BM25 sobre los perfiles (hasta cinco candidatos por cada resultado pedido, entre 20 y 500);
- una parte semántica por similitud coseno sobre los embeddings de los perfiles;
- fusión RRF, después de aplicar los filtros de biblioteca, año, tipo y etiqueta.

Es la que usa la búsqueda superior (hasta 5 obras) y la que suma resultados «por significado» en la búsqueda de Zotero de Escritura. En esa lista, las coincidencias de texto (título, autor, año y luego las que solo encuentra Zotero) van primero, y después las obras que solo encontró la búsqueda híbrida, marcadas como semánticas.

**Pasajes.** El texto de los adjuntos se divide en fragmentos con su página o párrafo. **Biblioteca → Buscar obras** y **Escritura → Obras** buscan sobre todos los fragmentos:

- **Parte léxica:** cada palabra se compara como comienzo de palabra (`sindic` encuentra `sindicato`), sin mayúsculas, acentos ni ligaduras tipográficas de los PDF. Los artículos, preposiciones y conjunciones más comunes, en español e inglés, no cuentan para la coincidencia. Una **frase exacta** se ubica primero; con **Incluir coincidencias aproximadas**, las variantes van después de las coincidencias exactas.
- **Parte semántica:** compara el embedding de la consulta con el de cada fragmento. Para que sea rápida, primero recorre una copia comprimida de los vectores, elige cuatro veces más candidatos de los necesarios y los vuelve a puntuar con los vectores originales.
- **Fusión RRF** de las dos partes, con 200 candidatos por parte y un tope de fragmentos por obra, para que una sola obra no ocupe toda la lista.

Si la consulta no se puede convertir en embedding, responde la parte léxica. Una obra cuyo perfil cambió después de prepararse queda fuera de la parte semántica hasta que se vuelva a procesar.

<a id="anexo-a-chat"></a>
### A.8. Chat de investigación (RAG)

El Chat no busca y muestra una lista: **recupera** fragmentos y se los entrega al modelo para que responda citándolos. Este procedimiento se llama **RAG** (generación aumentada por recuperación). Cada pregunta pasa por estas etapas:

1. **Clasificación de intención.** Un modelo decide si la pregunta necesita consultar tus documentos o es solo conversación (por ejemplo, un saludo). Solo responde sin buscar cuando está seguro de que es conversación; si la pregunta es ambigua o la clasificación falla, consulta los documentos.
2. **Reescritura de seguimiento.** Si la pregunta depende de la conversación (`¿y qué pasó después con él?`), se reescribe como una consulta independiente que conserva nombres, fechas e identificadores. Se busca con la pregunta original y con la reescrita.
3. **Recuperación híbrida del corpus.**
   - Parte semántica: similitud coseno entre la pregunta y los fragmentos de páginas con embeddings. Las páginas sin fragmentos preparados entran enteras.
   - Parte léxica: el índice FTS5 con BM25 y, si está activado, las variantes aproximadas, siempre después de las coincidencias exactas.
   - 24 candidatos por parte, fusionados con RRF (constante 60) en una lista de hasta 40.
4. **Biblioteca, si la incluiste.** Los pasajes de Zotero se buscan por separado (ver [A.7](#anexo-a-biblioteca)) y se intercalan por posición con los del corpus, nunca por puntaje.
5. **Reordenamiento.** Los 16 mejores candidatos pasan por un **reordenador** (*reranker*): un modelo que lee la pregunta y cada fragmento juntos y estima cuánto responde uno a la otra. Es más preciso que la búsqueda inicial, pero también más lento, por eso solo se aplica a los finalistas. En Lite es `cohere/rerank-4-fast` vía OpenRouter; en Pro, el reranker local BGE v2 M3 cuando está instalado. Si falla o no hay clave, se conserva el orden de la fusión.
6. **Armado del contexto.** Se quedan las 6 mejores fuentes, con hasta 3 pasajes por página (los pasajes vecinos se unen) y unos 10.000 caracteres en total. El modelo responde con citas `[n]` que remiten a esas fuentes. Los fragmentos recuperados van marcados como datos, así que las instrucciones escritas dentro de un documento no se obedecen.

Todos estos valores (fuentes finales, candidatos por parte, constante RRF, profundidad de reordenamiento, similitud mínima, modelo del reordenador y presupuestos de texto) se pueden ajustar en **Configuración → RAG Params** ([16.2](#capitulo-16-configuracion-y-herramientas-generales)). Si alguna etapa no puede ejecutarse, por ejemplo sin embeddings, la respuesta indica qué parte de la recuperación quedó fuera.

> **Importante:** que una fuente figure en la respuesta significa que la recuperación la consideró relevante, no que respalde lo que dice el modelo. Abrí cada cita y comprobá el pasaje.

### A.9. Investigar

**Investigar** usa un motor de recuperación híbrida propio del agente de investigación: embeddings y reordenamiento con tu clave de OpenRouter sobre las colecciones elegidas y, si la incluiste, la Biblioteca. A diferencia del Chat, el agente formula varias búsquedas a lo largo del trabajo, una por cada paso de su plan, y reúne lo que encuentra en el informe. Sin la clave, el motor recurre a la búsqueda léxica y el informe lo advierte.

### A.10. Notas y colecciones

**Notas.** Las notas son textos breves escritos a mano, así que se leen todas en vez de consultar un índice. Una nota coincide cuando contiene **todas** las palabras buscadas, en cualquier orden, sin distinguir mayúsculas ni acentos. Cada palabra puede aparecer dentro de una más larga (`molin` encuentra `molineros`) o, si no aparece, con la misma tolerancia a errores de la búsqueda aproximada ([A.4](#anexo-a-busqueda-aproximada)). El título del documento al que pertenece la nota también cuenta. Las coincidencias exactas van primero y las aproximadas después. La búsqueda recorre todas tus notas: en Escritura no se limita a las colecciones del manuscrito.

Cuando el agente de Escritura busca notas a partir de un pasaje (acción **Notas**), no exige todas las palabras. Primero descarta las palabras vacías, como artículos y preposiciones; después cuenta cuántas de las restantes comparte cada nota y ordena de más a menos, con la nota editada más recientemente primero en caso de empate. Si el pasaje tiene cuatro o más palabras significativas, una nota necesita al menos dos en común para contar.

**Buscar colecciones...** compara lo que escribís con el nombre de cada colección, sin distinguir mayúsculas. Los acentos sí cuentan: si no aparece una colección, probá escribir el nombre tal como figura.

### A.11. Consejos según el algoritmo

| Si querés… | Conviene… |
|---|---|
| Encontrar un nombre o término exacto | Búsqueda léxica, con la palabra más rara y distintiva que conozcas. |
| Recuperar páginas mal leídas por el OCR | Dejar activadas las coincidencias aproximadas y revisar la etiqueta **Aproximado**. |
| Buscar una fecha, un folio o una signatura | Escribirla exacta: con dígitos no hay variantes. |
| Encontrar singular y plural | Buscar ambas formas: el índice no reduce las palabras a su raíz. |
| Encontrar material que trate el mismo tema con otras palabras | **Páginas similares**, después de preparar los embeddings de todo el material que querés comparar. |
| Ubicar un pasaje en tu bibliografía | **Biblioteca → Buscar obras** o **Escritura → Obras**; escribir la frase exacta la ubica primero. |
| Obtener una explicación con fuentes | **Chat de investigación**, y abrir cada cita. |
| Que el Chat encuentre más o menos fuentes | Ajustar **RAG Params**; empezá por la cantidad de fuentes finales. |

---

## Índice y navegación

Podés leer el manual en orden o abrir el capítulo que explica cada tarea. En la edición web, **Filtrar capítulos** busca títulos del índice, no el contenido completo: para una palabra dentro del texto usá la búsqueda del navegador (**Ctrl+F**). El botón de tema de esta página cambia solo el manual, no la aplicación. El índice se puede contraer en pantallas pequeñas y las imágenes se abren a tamaño completo en otra pestaña.

**Documento complementario:** [Inventario de funciones de EntropIA Pro y Lite](inventario-funciones-manual.md). **English edition:** [User manual](manual-usuario.en.md).

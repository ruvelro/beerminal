# 🍺 Beerminal — Especificación v0.1

Estado: **M0 a M7 implementados**.

## 1. Objetivo

Terminal nativo para macOS, escrito en Rust, que se comporte como un terminal normal y añada solo
un puñado de funciones de productividad tomadas de Warp, con el menor consumo posible de CPU y RAM.

### Principios

1. **Terminal primero.** Cualquier programa (vim, htop, ssh, tmux) debe funcionar como en un terminal clásico.
2. **Reposo gratis.** Sin actividad no se redibuja ni se despierta ningún hilo.
3. **Seguridad por defecto.** Nada se ejecuta, se escribe en disco ni sale por red sin una acción explícita del usuario.
4. **Núcleo aislado.** La lógica de dominio no conoce la ventana, el sistema de archivos, la red ni SQLite.
5. **Local.** Sin cuenta, sin nube, sin telemetría.

### Fuera de alcance

Agentes, nube/sincronización, login, notebooks, editor de código, sesiones compartidas, voz,
plugins, implementación propia de SSH, Windows y Linux (el núcleo se mantiene portable, pero solo
se construye y prueba macOS).

## 2. Presupuesto de recursos

Son objetivos a validar con mediciones en el hito M0; si el renderizador elegido no los cumple, se
revisa antes de seguir.

| Métrica | Objetivo |
|---|---|
| CPU en reposo | 0 % (ningún temporizador periódico) |
| RAM, una ventana con una sesión | ≤ 60 MB |
| RAM del historial de pantalla, por sesión | unos 3 KB por línea a 110 columnas (≈ 15 MB con las 5 000 por defecto); ver abajo |
| Arranque en frío hasta prompt | ≤ 150 ms |
| Latencia tecla → píxel | ≤ 10 ms |
| Binario | ≤ 15 MB |

### Mediciones (2026-11-30, Apple Silicon, pantalla 1x, build release)

| Métrica | Objetivo | M0 | M1 | Estado |
|---|---|---|---|---|
| CPU en reposo | 0 % | 0,0 % | 0,0 % | Cumple |
| RAM en reposo (huella física) | ≤ 60 MB | 31–32 MB | 33–35 MB | Cumple |
| Pico de RAM durante el arranque | — | 108–110 MB | 108–112 MB | Transitorio (unos 2 s) |
| Tiempo hasta el primer fotograma | ≤ 150 ms | sin medir | 168–215 ms | **No cumple** |
| Binario release (sin `strip`) | ≤ 15 MB | 7,1 MB | 7,0 MB | Cumple |
| Latencia tecla → píxel | ≤ 10 ms | sin medir | sin medir | Pendiente |

Con tres pestañas abiertas (2026-12-01): CPU en reposo 0,0 % y 33 MB de RAM.

Desglose del arranque (2026-12-01, primer fotograma a los 156–157 ms con la ventana delante):

| Fase | Tiempo |
|---|---|
| Preparar adaptadores (`main`) | 3 ms |
| Crear el bucle de eventos (AppKit, vía winit) | 62 ms |
| Hasta que macOS da la aplicación por lanzada | 44 ms |
| Crear la ventana | 27 ms |
| Dispositivo gráfico, fuentes y primera pestaña | 7 ms |
| Primer dibujo y presentación | 14 ms |

Unos 133 ms son de AppKit y winit y unos 10 ms son código propio. El objetivo de 150 ms no es
alcanzable sin sustituir la capa de ventana; se deja como está y el objetivo pasa a ser no
añadir trabajo propio al arranque.

Historial de pantalla (2026-12-08, 111 columnas, `seq 1 N` como único programa): 33 MB sin
salida, 37 MB con 2 000 líneas, 46 MB con 5 000 y 62 MB con 10 000; con 20 000 y 300 000 líneas
(historial ya lleno a 10 000) se queda en 62–66 MB. El emulador guarda cada línea como una fila
completa de celdas de 24 bytes, así que el coste es de unos 2,9 KB por línea a ese ancho y crece
con el ancho de la ventana: a 428 columnas (3440 px) serían unos 10 KB por línea (calculado, no
medido). El objetivo inicial de 10 MB por 10 000 líneas no es alcanzable con
`alacritty_terminal`; por eso el valor por defecto de `scrollback.lines` baja de 10 000 a
5 000: con el historial lleno tras 300 000 líneas la huella medida pasa de 66 a 51 MB.
Reducirlo de verdad exigiría un historial compacto propio (líneas recortadas a su
contenido), que queda fuera de esta versión.

El pico de memoria viene de inicializar el dispositivo gráfico (wgpu/Metal), no de las fuentes.

Medidas de diseño: redibujado solo ante cambios (daño), scroll acotado y configurable, sin runtime
asíncrono (hilos + canales), índices (PATH, historial) cargados de forma perezosa, dependencias mínimas.

## 3. Modelo de funcionamiento

### 3.1 Integración con la shell

Al lanzar la shell local se carga un script de integración **sin tocar los dotfiles del usuario**
(en zsh, mediante un `ZDOTDIR` propio que primero carga la configuración del usuario). El script
emite marcas que el terminal interpreta:

Una marca es la secuencia `ESC ] 7717 ; <nonce> ; <evento> [; clave=valor]… BEL`, con los valores
codificados con `%XX`:

| Evento | Significado |
|---|---|
| `prompt-start` | La shell va a dibujar el prompt |
| `command-start;cmd=…` | El usuario ha enviado un comando y va a ejecutarse |
| `command-end;status=N` | El comando ha terminado, con su código de salida |
| `context;cwd=…;user=…;host=…;shell=…` | Dónde está la shell: directorio, usuario, host y tipo |

Todas las marcas llevan un **nonce de sesión** de 128 bits generado por el terminal. Una marca sin
el nonce correcto se ignora, de modo que la salida de un programa (`cat` de un archivo malicioso,
un servidor remoto) no puede falsificar comandos, códigos de salida ni metadatos. El script guarda
el nonce en una variable de la shell y lo borra del entorno, así que los programas lanzados desde
ella no lo heredan. El nonce no protege frente a código local que ya se ejecuta con tu usuario,
que no es la amenaza que cubre.

Se usa un único formato privado en lugar de OSC 133 y OSC 7 porque esos estándares no tienen dónde
llevar el nonce. El fin del prompt (`prompt-end`) se añadirá en M3, que es quien lo necesita.

Shells: zsh en la primera versión; bash en M5 (necesario para servidores remotos); fish después.

### 3.2 Dos modos de entrada

- **Modo editor** (entre el fin del prompt y Enter): las teclas las gestiona el editor de Beerminal
  y no llegan a la shell. Aquí viven historial, autocompletado, resaltado y sugerencias. Al pulsar
  Enter se envía la línea completa a la shell como pegado delimitado (bracketed paste).
- **Modo directo** (mientras corre un comando, o si no hay integración): las teclas van tal cual al
  programa. Contraseñas de `sudo` o `ssh`, REPLs y aplicaciones a pantalla completa nunca pasan por
  el editor ni por el historial.

El editor se dibuja **en línea, a continuación del prompt del usuario** (se respeta su prompt:
starship, p10k, etc.), no en una caja fija abajo como Warp. Ver pregunta abierta 1.

Si una shell no emite marcas (servidor sin integrar, `docker exec`, etc.), todo funciona en modo
directo como un terminal clásico.

### 3.3 Bloques

Cada comando con su salida forma un bloque: comando, directorio, host, inicio, duración, código de
salida y rango de líneas de salida. Los bloques permiten copiar la salida, relanzar, saltar entre
comandos y detectar errores. Visualmente son discretos: una marca en el margen, roja si falló.

## 4. Funciones

### 4.1 Emulación de terminal (M0–M1)

- Compatibilidad xterm-256color y color verdadero, pantalla alternativa, ratón, pegado delimitado.
- Scroll hacia atrás (5 000 líneas por defecto), selección, copiar/pegar, redimensionado.
- Enlaces: se abren con ⌘+clic; solo esquemas `http` y `https`. Los `file` se muestran en el Finder.
- Fuente y tamaño configurables. Sin ligaduras ni imágenes en la primera versión.

### 4.2 Editor de entrada (M3)

- Edición de línea con los atajos habituales de macOS y de readline (⌥←/→, ⌃A/E/K/U/W, etc.).
- Multilínea con ⇧Enter y continuación automática si hay comillas o bloques sin cerrar.
- Deshacer/rehacer.

### 4.3 Resaltado de sintaxis al escribir (M3)

Tokenizador propio y ligero (sin tree-sitter), en el núcleo, que se ejecuta en cada pulsación.

| Clase | Ejemplo | Comportamiento |
|---|---|---|
| Comando válido | `git` | Color de comando si existe en PATH, alias, función o builtin |
| Comando desconocido | `gti` | Color de error |
| Subcomando | `commit` | Solo para comandos con firma conocida |
| Opción | `-m`, `--all` | |
| Cadena | `"texto"` | Comilla sin cerrar se marca como error |
| Variable | `$HOME`, `${x}` | |
| Operador | `\|`, `&&`, `;`, `>` | |
| Ruta | `src/main.rs` | Subrayada si existe |
| Comentario | `# nota` | |

La validez de comandos y rutas se consulta contra cachés (índice del PATH, listado del directorio
actual) que se actualizan fuera del hilo de interfaz; el resaltado nunca bloquea la escritura.

### 4.4 Historial (M3)

- Cada entrada guarda: comando, usuario, hostname, shell, directorio, código de salida, inicio y duración.
- **↑/↓** navegan el historial del host actual; si hay texto escrito, filtran por prefijo.
- **⌃R** abre búsqueda difusa con directorio, código de salida y fecha.
- **Sugerencia fantasma** de la entrada más reciente que coincide; → la acepta.
- **Borrado:** una tecla sobre la entrada seleccionada (en ↑/↓ o en ⌃R) la elimina de la base de
  datos, con opción de eliminarla también del archivo de historial de la shell. Borrado múltiple
  desde la búsqueda.
- Importación inicial del `~/.zsh_history` existente (solo el texto del comando).
- Un comando que empieza por espacio no se guarda.
- Límite configurable de entradas por host, con purga de las más antiguas.

### 4.5 Autocompletado con Tab (M4)

- Fuentes: comandos (PATH, alias, funciones, builtins), rutas y archivos, variables de entorno,
  ramas y remotos de git, hosts de `~/.ssh/config` y `known_hosts`, objetivos de `make`, scripts de
  `package.json`.
- Un candidato: se completa. Varios: se completa el prefijo común y se muestra un menú navegable.
- Coincidencia por prefijo y, en su defecto, difusa. Respeta espacios y caracteres escapados.
- Firmas de opciones y subcomandos para un conjunto pequeño de comandos comunes (git, docker, ssh,
  cargo, npm, brew, systemctl…), en archivos de datos propios. No se incorporan las especificaciones
  de Fig por peso.
- Las fuentes son extensibles mediante un trait del núcleo; cada una vive en su propio archivo.

### 4.6 SSH (M5)

- Se usa el binario `ssh` del sistema. Beerminal no gestiona claves ni contraseñas.
- Al detectar una sesión `ssh` interactiva se ofrece **integrar** la shell remota: el script de
  integración se envía por la propia conexión y se evalúa en memoria, sin escribir nada en el
  servidor. Se pregunta la primera vez por host y se recuerda la respuesta.
- **Historial por servidor:** la identidad es `usuario@hostname` tal como lo comunica la shell
  remota, más el tipo de shell. El alias de `~/.ssh/config` se guarda como etiqueta. El historial
  remoto se almacena solo en local.
- Autocompletado y resaltado remotos: las consultas (listado de archivos, comandos disponibles) se
  hacen por la misma conexión, ocultas al usuario y con cachés agresivas. Es la parte técnicamente
  más delicada; si una consulta tarda, el Tab no bloquea.
- Paleta de hosts: lista de `~/.ssh/config` más los últimos servidores usados.

### 4.7 Diagnóstico de errores con IA (M6)

**Disparo.** Al terminar un comando con código distinto de cero aparece un aviso discreto con un
atajo. Bajo demanda por defecto; modo automático opcional. Lista configurable de comandos excluidos
(`grep`, `diff`, `test`, donde salir con 1 es normal).

**Contexto enviado.** Comando, código de salida, últimas N líneas de salida (límite de tamaño),
directorio, sistema, shell, rama de git y los últimos comandos del bloque. Antes de enviar se
aplica la redacción de secretos (4.8). La primera vez se pide consentimiento y siempre se puede
desplegar el contenido exacto que se va a enviar.

**Respuesta.** Estructurada y validada contra un esquema estricto: explicación breve y, como
máximo, una acción propuesta.

| Acción | Comportamiento |
|---|---|
| Comando | Se inserta en el editor. El usuario pulsa Enter. Nunca se ejecuta solo. |
| Parche de archivo | Se muestra el diff. Una tecla lo aplica; otra lo deshace. |

Reglas del parche de archivo:

- La ruta se canoniza (resolviendo enlaces simbólicos) y debe quedar bajo el directorio actual.
- Solo archivos de texto existentes y por debajo de un tamaño máximo.
- Se comprueba que el archivo no ha cambiado desde que se leyó (hash).
- Escritura atómica (temporal + renombrado), conservando permisos, con copia de seguridad para deshacer.
- En sesiones SSH no hay parches de archivo, solo comandos propuestos.

Los comandos propuestos que coinciden con patrones destructivos (`rm -rf`, `sudo`, `dd`, `mkfs`,
`curl … | sh`, redirecciones sobre dispositivos) se marcan con una advertencia visible.

**Proveedores.** Trait `AiProvider` en el núcleo con cinco adaptadores: API de Anthropic, endpoint
compatible con OpenAI, OpenRouter, el plan de ChatGPT y Ollama local. El puerto `AiAccounts`
inicia y cierra sesión en el navegador con los que lo permiten. Proveedor, modelo y prompt de sistema son configurables. Los
detalles de cada API se verifican contra su documentación al implementar M6.

No es un agente: una petición, una respuesta, sin bucle ni herramientas.

### 4.8 Redacción de secretos (M3, usada en M6)

Patrones para claves de API, tokens, claves privadas, contraseñas en URLs y variables tipo
`*_TOKEN=`. Se aplica en tres puntos: antes de guardar en el historial (configurable), antes de
enviar a la IA (siempre) y opcionalmente en pantalla.

### 4.9 Temas (M1, ampliado en M3)

- Un tema es un archivo TOML en `~/.config/beerminal/themes/` con: 16 colores ANSI, fondo, texto,
  cursor, selección, colores de interfaz (pestañas, menús, marcas de bloque) y colores del
  resaltado de sintaxis.
- Temas incluidos: uno oscuro y uno claro propios, más dos o tres populares.
- Opción de seguir el modo claro/oscuro del sistema con un tema para cada uno.
- Cambio de tema en caliente desde la paleta. Los archivos se recargan al recuperar el foco, sin
  vigilante de archivos permanente.
- Un tema inválido no rompe el arranque: se informa del error y se usa el tema por defecto.
- Importador de temas de Alacritty/iTerm: posterior a la primera versión.

### 4.10 Interfaz y extras (M7)

Pestañas, paneles divididos, búsqueda en la salida, paleta de comandos, notificación al terminar un
comando largo con la ventana en segundo plano, corrección de erratas sin IA (`git psuh`), snippets
con parámetros en un archivo local y restauración de pestañas y directorios al reabrir.

## 5. Arquitectura

### 5.1 Capas

Workspace de Cargo. La regla de dependencia se impone con los límites entre crates: las flechas
solo apuntan hacia dentro.

```
            ┌──────────────────────────────────────────┐
            │ beerminal (binario): composición y arranque│
            └──────────────────────────────────────────┘
                 │          │          │          │
            ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐
            │   ui   │ │  term  │ │ infra  │ │   ai   │   adaptadores
            └────────┘ └────────┘ └────────┘ └────────┘
                 │          │          │          │
            ┌──────────────────────────────────────────┐
            │ core: dominio puro y puertos (traits)      │
            └──────────────────────────────────────────┘
```

| Crate | Responsabilidad | Dependencias externas principales |
|---|---|---|
| `beerminal-core` | Dominio: bloques, sesiones, historial, editor de línea, resaltado, motor de completado, redacción, temas, propuestas de IA y su validación. Define los puertos. Sin E/S. | Ninguna relevante (`thiserror`, `serde`) |
| `beerminal-term` | PTY, emulación (`alacritty_terminal`), filtro de marcas de integración, scripts de shell | `alacritty_terminal` |
| `beerminal-infra` | SQLite, sistema de archivos, configuración, portapapeles, llavero | `rusqlite`, `toml`, `arboard`, `security-framework` |
| `beerminal-ai` | Clientes HTTP de los proveedores e inicios de sesión (PKCE, ID token) | `ureq` (con rustls), `serde_json`, `ring`, `base64` |
| `beerminal-ui` | Ventana, renderizado, entrada de teclado y ratón, menús | `winit`, `wgpu`, `glyphon` |
| `beerminal` | Punto de entrada: construye los adaptadores y los inyecta | — |

### 5.2 Puertos del núcleo

Un archivo por puerto en `ports/`: `AiProvider` y `AiAccounts`, `Clipboard`, `FileSystem`,
`HistoryStore`, `Notifier`, `UrlOpener`, `PatchWriter`, `RemoteHostStore`, `SecretStore`,
`SettingsSource`, `TerminalSession`, `UpdateChecker` y `WindowStateStore`. La hora la pasa quien
llama, como parámetro. El núcleo se prueba con implementaciones falsas en memoria; ningún test
del núcleo toca disco, red ni reloj real.

### 5.3 Estructura del núcleo

```
beerminal-core/src/
  shell/        marcas de integración, nonce, contexto (usuario, host, directorio)
  block/        bloque, estado, código de salida
  screen/       celdas, instantánea, paneles, barras y avisos
  history/      entrada, clave de host, búsqueda, política de guardado
  input/        búfer de línea, cursor, operaciones de edición, deshacer
  keys/         teclas, atajos y su codificación
  mouse/, paste/, links/   ratón, pegado y enlaces
  highlight/    tokenizador, clases de token, clasificador
  completion/   motor, candidato, ranking, fuentes
  correction/, followup/, snippet/, palette/   erratas, siguiente paso, snippets, paleta
  remote/       consultas de archivos a una shell remota
  redaction/    patrones y redactor
  diagnosis/    contexto de error, propuesta, validación de parches, avisos de peligro
  config/, theme/   ajustes y temas
  ports/        un archivo por trait
```

### 5.4 Concurrencia

Sin runtime asíncrono. Hilo principal para la interfaz; por cada terminal, un hilo lector y uno
escritor de su PTY; un único hilo para el historial (SQLite), compartido por todas las pestañas, y
otro para las preguntas al disco. El resto son hilos de una sola tarea que nacen cuando hacen
falta y mueren al acabar: una petición a la IA, una lectura del llavero, un inicio de sesión, el
aviso de versión, el cierre de un terminal. Comunicación por canales; el hilo principal se
despierta solo cuando hay algo que dibujar.

## 6. Normas de código

- **Archivos concretos:** un concepto por archivo; referencia de 200–300 líneas como máximo. Si
  crece, se divide.
- **Funciones cortas** con un único propósito y nombre que lo describa; sin parámetros booleanos
  ambiguos (se usan enums).
- **Tipos con significado:** `HostName`, `ExitCode`, `SessionNonce`, `CanonicalPath` en lugar de
  `String`/`i32`/`PathBuf` sueltos. Los estados inválidos no deben poder representarse.
- **Errores:** `Result` con tipos de error propios por crate. Prohibido `unwrap`, `expect` y
  `panic!` fuera de tests (lints de clippy en modo `deny`).
- **`unsafe`:** `#![forbid(unsafe_code)]` en `core`, `infra` y `ai`. En `term` y `ui`, solo si una
  API de plataforma lo exige, aislado en un módulo y con comentario que justifique la invariante.
- **Dependencias:** cada una nueva se justifica. `Cargo.lock` versionado, `cargo-deny` (licencias y
  fuentes) y `cargo-audit` en el script de verificación.
- **Tests:** unitarios en el núcleo para toda la lógica; tests de tabla para tokenizador, redactor y
  validación de parches; tests de integración con una PTY real para las marcas de shell.
- **Verificación única:** `script/check` ejecuta `fmt`, `clippy`, tests, `deny` y `audit`. En GitHub
  Actions (`.github/workflows/check.yml`) corre en macOS con cada pull request y cada cambio en
  `main`.
- **Idioma:** código, identificadores y comentarios en inglés; documentación de usuario en español.

## 7. Seguridad

| Riesgo | Mitigación |
|---|---|
| Salida de un programa que falsifica marcas de integración | Nonce de sesión en todas las marcas |
| Secuencias de escape peligrosas | Portapapeles por secuencia de escape (OSC 52) desactivado, tanto escribir como leer; consultas que devuelven el título u otros datos al programa, desactivadas |
| Pegado malicioso | Pegado delimitado; aviso si el texto pegado tiene varias líneas o caracteres de control |
| Fuga de secretos a la IA | Redacción obligatoria, vista previa del envío, consentimiento inicial, límite de tamaño |
| Respuesta de la IA manipulada por la salida del terminal | La respuesta es dato no fiable: esquema estricto, ninguna acción sin confirmación, aviso en comandos destructivos y en parches a archivos que se ejecutan solos (arranque de la shell, `.git/`, `.ssh/`, `.envrc`…) |
| Parche que escribe fuera del proyecto | Canonización de ruta, confinamiento al directorio actual, comprobación de hash, escritura atómica y copia de seguridad |
| Claves de API en disco | Se guardan en el llavero de macOS; nunca en el archivo de configuración ni en logs. Solo se escriben cuando el usuario las teclea en el panel de ajustes. En la aplicación firmada son ítems ligados a su firma: macOS pregunta antes de dárselos a otro programa |
| Servidor que se hace pasar por otro | El historial de una shell remota se guarda por el destino que el usuario tecleó, no por el nombre que la shell dice tener |
| Historial legible por terceros | Base de datos con permisos `0600` en directorio `0700`; redacción opcional al guardar; comandos con espacio inicial no se guardan |
| Contraseñas capturadas | El modo directo nunca registra teclas; solo se guarda lo enviado desde el modo editor |
| Integración remota no deseada | Consentimiento por host. El script no deja nada en el servidor, salvo con zsh: un directorio temporal privado con su `.zshenv`, sin el nonce, que el propio zsh borra al leerlo |
| Cadena de suministro | Dependencias mínimas y auditadas, lockfile versionado |
| Credenciales de un inicio de sesión | PKCE, `state` y `nonce` nuevos en cada intento; vuelta del navegador solo a `127.0.0.1`/`localhost` en un puerto que elige el sistema; firma del ID token comprobada con las claves publicadas. La sesión de ChatGPT, en un archivo `0600` escrito de forma atómica; la de Claude la guarda `ant` |
| Tráfico de red inesperado | Las únicas conexiones salientes son al proveedor de IA configurado y, solo si se activa `updates.check`, una pregunta a GitHub por la última versión. Sin telemetría ni actualización automática |

Los logs nunca contienen comandos, salida ni claves; solo eventos y errores internos.

### Límites conocidos

- **Llavero sin firma:** una compilación sin identidad de firma guarda las claves con
  `/usr/bin/security`, y otro programa del mismo usuario puede pedirlas con esa herramienta. La
  aplicación firmada no (ver la tabla).
- **Nonce:** el de una sesión remota viaja en los argumentos de `ssh`, visibles con `ps` en la
  máquina local mientras dura la conexión; para aprovecharlo hace falta además poder escribir
  en la salida de ese terminal. Con bash, `PS1` solo nombra la variable que lleva la marca, así
  que un `PS1` exportado no se lo pasa a los programas (salvo con `shopt -u promptvars`).

## 8. Configuración y datos

| Qué | Dónde |
|---|---|
| Configuración | `~/.config/beerminal/config.toml` |
| Temas del usuario | `~/.config/beerminal/themes/*.toml` |
| Snippets | `~/.config/beerminal/snippets.toml` |
| Historial y estado | `~/Library/Application Support/beerminal/history.db` |
| Claves de API | Llavero de macOS |

Una configuración inválida no impide arrancar: se usa el valor por defecto de la clave afectada y
se muestra el error.

## 9. Hitos

Cada hito termina con algo usable y con las mediciones del apartado 2 repetidas.

| Hito | Contenido | Hecho cuando |
|---|---|---|
| M0 | Workspace, lints, `script/check`, ventana que muestra una shell | Se puede usar `ls` y `vim`; presupuesto de recursos medido |
| M1 | Terminal clásico completo, configuración, temas | Sirve como terminal diario sin extras |
| M2 | Integración zsh, nonce, bloques, códigos de salida | Los bloques se delimitan bien y las marcas falsas se ignoran |
| M3 | Editor de entrada, resaltado, historial, sugerencia fantasma, redacción | Historial navegable y borrable; resaltado sin retardo perceptible |
| M4 | Autocompletado con Tab | Comandos, rutas, git y hosts SSH se completan |
| M5 | Integración bash, SSH, historial por servidor | Historial separado por servidor; Tab funciona en remoto |
| M6 | Diagnóstico de errores con IA | Comando propuesto y parche con deshacer, en local |
| M7 | Pestañas, paneles, búsqueda, paleta, notificaciones, erratas, snippets, restauración | Todo |

## 9 bis. Desviaciones respecto a esta especificación

- **Consultas de color:** los programas que preguntan el color de fondo o de texto (vim lo hace al
  arrancar) reciben respuesta con los colores del tema. Sigue sin responderse a consultas de tamaño
  de ventana ni al portapapeles.
- **Aviso de pegado:** se pregunta si el texto tiene algún salto de línea (también uno solo al
  final) o caracteres de control. Se desactiva con `paste.confirm = false`.
- **Recarga de configuración:** al recuperar el foco se recargan `config.toml` y el tema en uso.
  `scrollback.lines` y `shell.program` solo afectan a sesiones nuevas.
- **Rectángulos:** fondos, subrayados y cursores se dibujan como glifos personalizados de glyphon,
  sin una segunda tubería gráfica.
- **Texto en rejilla:** el tamaño de fuente se ajusta ligeramente (como mucho un 6 %) para que el
  ancho de cada carácter sea un número entero de píxeles. Emojis y símbolos de fuentes de reserva
  se colocan en su celda de forma independiente.
- **Bucle de E/S propio (M2):** el terminal lee la PTY con su propio hilo en lugar del de
  `alacritty_terminal`, para separar las marcas de la shell antes de que lleguen al emulador.
- **Posición de los bloques (M2):** se sigue línea a línea de forma exacta, también con el historial
  de pantalla lleno. Se pierde (las marcas del margen desaparecen, los datos del bloque no) al
  redimensionar la ventana, con `scrollback.lines = 0` y en comandos lanzados en pantalla alternativa.
- **Integración solo en zsh (M2):** otras shells funcionan como terminal clásico. Se desactiva con
  `shell.integration = false`. Los scripts se instalan en
  `~/Library/Application Support/beerminal/shell/zsh`, con permisos solo para el usuario.
- **Editor de entrada (M3):** se activa cuando zsh avisa de que el prompt está dibujado (marca
  `prompt-end`, emitida desde un gancho `line-init` de zle). Las teclas que el editor no maneja
  (Tab, Esc, teclas de función, combinaciones con Control no reconocidas) entregan la línea al
  editor de zsh, con el cursor en la misma posición; así sigue funcionando el autocompletado de
  zsh hasta M4. Lo que se teclea mientras un comando está en marcha va a la shell, no al editor.
- **Historial (M3):** se graba lo que la shell dice haber ejecutado (no lo que se tecleó), con su
  código de salida. `⌘⌫` sobre una entrada (navegando con ↑/↓ o en la búsqueda) la borra de la
  base de datos con sobrescritura (`secure_delete`). **No** se borra del `~/.zsh_history`: zsh
  mantiene su historial en memoria y lo reescribiría. La búsqueda es por palabras (todas deben
  aparecer, en cualquier orden), no difusa carácter a carácter.
- **Nombres de comandos (M3):** en lugar de explorar el PATH, zsh envía sus alias, funciones,
  builtins y programas conocidos cuando cambian. Sirve igual en servidores remotos.
- **Rutas existentes (M3):** la comprobación se hace en el hilo de interfaz, una vez por palabra
  y prompt, no en segundo plano. Un volumen de red colgado podría bloquear la escritura.
- **Redacción (M3):** se aplica al guardar en el historial (`history.redact`). Es una red de
  seguridad por formas conocidas; no reconoce cualquier secreto. No hay redacción en pantalla.
- **Repetición de teclas (M3):** al arrancar como aplicación se desactiva para Beerminal el
  selector de acentos de macOS al mantener pulsada una tecla; tiene efecto desde el siguiente arranque.
- **Tecleo sintético (M3):** con pulsaciones inyectadas por automatización a máxima velocidad solo
  llega a la aplicación una parte. Con un teclado real, tecleando rápido, no se pierde nada
  (comprobado por el usuario el 2026-11-30). Se considera un efecto de la automatización.
- **Autocompletado (M4):** el motor y cada fuente viven en `beerminal-core/src/completion`; las
  fuentes leen archivos a través del puerto `FileSystem`, sin lanzar procesos (las ramas de git
  se leen de `.git/refs` y `packed-refs`). Tab con un candidato lo completa; con varios escribe
  la parte común y abre un menú. Sin ningún candidato, Tab pasa la línea al autocompletado de zsh.
- **Firmas (M4):** tabla en código (`signature_data.rs`) para git, docker/podman, cargo, npm/pnpm,
  brew, ssh, scp/sftp/rsync, cd, make, yarn y which/man. No conoce qué opciones llevan valor, así
  que tras una (`git -C ruta …`) puede confundir el valor con el subcomando. `systemctl` no se
  incluye (no existe en macOS).
- **Límites del autocompletado (M4):** la consulta de archivos se hace en el hilo de interfaz al
  pulsar Tab; solo funciona en la shell local (en servidores llegará con M5); la coincidencia es
  por prefijo, luego sin distinguir mayúsculas y, por último, por letras en orden.
- **Bash (M5):** integrado desde la versión 3.2 (la de macOS). Se arranca con el script de
  integración como `--rcfile`, que antes carga lo que cargaría una shell de inicio de sesión. Un
  comando que es solo un subshell, como `(exit 1)`, se detecta al terminar (por el historial de
  bash), así que su bloque no abarca su salida. En bash 3.2 no hay pegado delimitado: una línea
  de varias líneas enviada desde el editor se ejecuta línea a línea.
- **Sesiones SSH (M5):** la integración local define una función `ssh` que actúa solo en
  conexiones interactivas (sin comando remoto, sin `-N`, `-W`, `-T`…). Pide permiso al terminal;
  este genera un **nonce distinto para la shell remota** y se lo entrega por el canal del teclado
  con el eco desactivado. El nonce local nunca sale de la máquina, y el remoto deja de valer
  cuando termina el comando `ssh`. Una shell remota no puede pedir más integraciones.
- **Arranque remoto (M5):** los scripts viajan codificados en el comando de `ssh` y se evalúan
  con `sh`, sea cual sea la shell de inicio de sesión del servidor. Para bash no se escribe nada
  en el servidor. Para zsh, que solo lee sus archivos de inicio de un directorio, se crea un
  directorio temporal privado que el propio script borra en cuanto zsh lo ha leído (desviación
  de «sin escribir nada en el servidor»). Cualquier otra shell arranca normal, sin integración.
- **Consentimiento (M5):** `ssh.integration = "ask"` (por defecto) pregunta la primera vez por
  destino y recuerda la respuesta en la base de datos; `"always"` y `"never"` no preguntan.
- **Historial por servidor (M5):** la clave es usuario, máquina y si la shell es remota. Es el
  terminal, no la shell, quien marca un contexto como remoto, y la máquina de una shell remota
  es el destino que tecleaste en `ssh` (`web`, `ana@web`, un alias), no el nombre que ella dice
  tener: un servidor no puede escribir en tu historial local ni en el de otro servidor. El
  usuario sí es el que declara, para que `root` tras un `sudo -i` tenga el suyo. El mismo
  servidor alcanzado con dos nombres tiene dos historiales. La base de datos lleva su versión
  en `user_version` y se migra sola: lo anterior a las shells remotas se considera local, y el
  historial remoto guardado bajo nombres declarados se borra una vez (el de cada servidor se
  vuelve a importar de su propio archivo al entrar).
- **Archivos remotos (M5):** el terminal pregunta a la shell remota tecleándole una secuencia de
  teclas (`ESC [ 7717 ~`) seguida de `id;ls|cat;ruta` y un separador; la shell responde con una
  marca autenticada. La ruta se codifica para que no pueda contener separadores ni caracteres de
  control, y la shell solo lista o lee, nunca evalúa. Solo se pregunta mientras hay un prompt
  esperando, como máximo 48 veces por línea, y archivos de hasta 256 KB. Tab no bloquea: si la
  respuesta aún no ha llegado, se completa cuando llega.
- **Pendiente de M5:** sesiones SSH anidadas y fish. Las pruebas automáticas usan un `ssh`
  simulado que ejecuta el comando remoto con otra carpeta personal y otra shell en esta misma
  máquina; contra servidores reales lo ha probado el usuario a mano.
- **Diagnóstico con IA (M6):** desactivado hasta elegir `ai.provider`. Tras un fallo se ofrece
  `⌘I`; la primera vez por proveedor se muestra lo que se va a enviar y hay que aceptarlo (se
  recuerda). `ai.automatic = true` lo lanza solo, respetando ese consentimiento. No se ofrece para
  comandos cuyo fallo es normal (`grep`, `diff`, `test`…) ni para interrupciones.
- **Qué se envía (M6):** comando, código de salida, las últimas 80 líneas de salida (8 KB como
  mucho), directorio, shell, rama de git y los últimos comandos, todo pasado por la redacción de
  secretos. Solo viaja al proveedor configurado. Los endpoints deben ser `https://`, salvo en
  `localhost`.
- **Respuesta (M6):** un único objeto JSON con explicación y, como mucho, una acción. Se trata
  como dato no fiable: se le quitan los caracteres de control y se descarta la acción si está
  incompleta. Un **comando** propuesto se coloca en la línea, nunca se ejecuta; si parece
  destructivo se avisa. Un **cambio de archivo** es «sustituir este fragmento, que aparece una
  sola vez, por este otro»: se resuelve la ruta real (enlaces simbólicos incluidos) y debe quedar
  dentro del directorio del comando; se escribe de forma atómica solo si el archivo no ha cambiado,
  con copia en `~/Library/Application Support/beerminal/backups`. `⌥⌘Z` deshace el último. En
  servidores remotos los cambios de archivo solo se describen.
- **Proveedores (M6):** Anthropic (API de mensajes, con salida estructurada y, donde el modelo lo
  admite, reintento automático del servidor ante un rechazo de seguridad; modelo por defecto
  `claude-opus-5-5`), cualquier servicio compatible con OpenAI, y Ollama. La clave se lee del
  llavero de macOS en cada petición.
- **Sin verificar en M6:** una llamada real a un proveedor (las pruebas usan un servidor local que
  comprueba la forma de la petición) y el panel de respuesta dibujado en la ventana.
- **Pestañas (M7):** cada pestaña tiene su sesión, su editor, su historial en memoria, su
  asistente y sus avisos; la base de datos del historial es compartida. La barra solo aparece con
  dos o más pestañas y ocupa la primera fila (desde la revisión posterior se muestra siempre,
  con un botón `+`, pestañas de igual ancho y `×` para cerrar; `tabs.always_show_bar = false`
  vuelve a ocultarla con una sola pestaña). Una pestaña nueva se abre en el directorio de la
  actual. Las pestañas en segundo plano no se dibujan; se marcan con `•` cuando termina un comando,
  suena la campana o un servidor pregunta algo. El historial que otra pestaña añade se ve al
  cambiar de servidor o al abrir otra pestaña, no al instante.
- **Paneles divididos (M7):** `⌘D` parte en dos el sitio del terminal actual y abre otro a su
  derecha, y `⇧⌘D` debajo, en la misma pestaña y directorio; se pueden mezclar direcciones
  (cada panel se divide por su cuenta). `⌘]` y `⌘[` pasan el teclado de uno a otro, igual que
  un clic, y `⌘W` cierra el que lo tiene: su vecino ocupa el hueco. Entre paneles hay una
  línea de una celda que se arrastra con el ratón para repartir el espacio. La rueda mueve el
  panel que está bajo el puntero. No se dibuja nada nuevo: cada panel es una sesión con su
  rejilla, y la ventana las compone en la única rejilla que ya pintaba (`screen::pane_tree`
  guarda el árbol de divisiones, `screen::panes` coloca cada uno). El panel sin teclado se ve
  atenuado y sin cursor; la marca de cada bloque va en el margen izquierdo o sobre la línea
  que separa su panel. La paleta, los ajustes, la búsqueda y los avisos aparecen en el panel
  con el teclado. Un panel necesita 20 columnas y 4 filas: si la mitad no llega, se dice y no
  se divide. Al salir se guarda el árbol de cada pestaña con sus proporciones.
- **Búsqueda (M7):** `⌘F` busca texto literal en la salida y el historial de pantalla; distingue
  mayúsculas solo si se escriben. La coincidencia queda seleccionada (se copia con `⌘C`).
- **Erratas (M7):** si un comando termina con «orden no encontrada» (127) y hay un único comando
  conocido a una o dos erratas, se ofrece corregido como sugerencia en el siguiente prompt; lo
  mismo con subcomandos de las órdenes con firma conocida (`git stauts`). Nunca se ejecuta solo.
- **Seguridad, segunda tanda (añadido):** el consentimiento para enviar a la IA pide `⌘Intro`,
  como aplicar un cambio de archivo; `ai.endpoint` se valida por el host real de la dirección y
  no admite parte de usuario (`http://localhost:x@otro`); las peticiones a los proveedores no
  siguen redirecciones, para que la clave no viaje a otra dirección; `ant` solo se usa si es un
  programa compilado (Apache Ant es un script); y la respuesta a «¿integrar la shell del
  servidor?» no se teclea pasados 100 s, porque la shell deja de esperarla a los 120 y lo
  tecleado acabaría en la conexión.
- **Limpieza (añadido):** las escrituras de archivos de infraestructura pasan por un único
  `write_atomically` (archivo aparte creado nuevo y privado, `fsync`, renombrado). El editor de
  línea se mueve y borra por caracteres completos (grafemas): un emoji compuesto o una letra con
  acento descompuesto ya no se parten. `\~` + Tab completa dentro del archivo llamado `~`, no en
  la carpeta personal. Queda como límite que los acentos descompuestos (NFD) no se dibujan: la
  rejilla guarda un carácter por celda.
- **Arranque de bash (corregido):** con la configuración regional en UTF-8, bash 3.2 (el de
  macOS) tardaba unos 26 s en dar el primer prompt: sustituir miles de saltos de línea en una
  cadena larga es cuadrático en esa versión. La lista de comandos se une ahora con `tr` y las
  respuestas sobre archivos se codifican línea a línea. Lo destapó el CI, cuyo entorno usa UTF-8;
  los tests de bash fijan ya esa configuración.
- **Siguiente paso (añadido):** tras un comando sencillo que termina bien se ofrece el paso
  habitual en el siguiente prompt, por el mismo camino que las erratas y sin panel: `cd` tras
  `mkdir`, `git clone`, `git init` y `cargo new`; `git commit` tras `git add`; `git push` tras
  `git commit`; activar el entorno tras `python -m venv`; ejecutar tras `chmod +x`. La línea se
  parte en palabras sin interpretarla: con un metacarácter sin comillas o una opción desconocida
  no se ofrece nada, y los nombres se repiten literales, con sus comillas.
- **Aire entre bloques (añadido):** `blocks.spacing` (activo por defecto) deja una fila vacía
  entre el comando y su salida y otra antes del prompt. La inserta el emulador al ver las marcas
  `command-start` y `command-end`, no la shell, así vale para zsh, bash y servidores sin tocar sus
  scripts. La segunda fila solo se añade si hubo salida y el cursor quedó al principio de una
  línea; las filas vacías no forman parte de la salida del bloque que se envía a la IA. Tamaño de
  letra por defecto 14 (antes 13) y margen 8 (antes 6).
- **Notificaciones (M7):** al terminar un comando de `notify.after_seconds` o más con la ventana
  sin foco o en otra pestaña. Se envían con `osascript`, pasando los textos como argumentos y no
  como código. macOS las muestra a nombre de «Editor de scripts».
- **Paleta y snippets (M7):** `⌘P` reúne snippets (`[snippets]` en `config.toml`, con huecos
  `{{nombre}}` que se piden uno a uno), conexiones `ssh` del historial, acciones y los temas
  incluidos. Todo lo que produce un comando lo deja en la línea, sin ejecutarlo. El tema elegido
  en la paleta dura hasta recargar la configuración; los temas propios se eligen en `config.toml`.
- **Restauración (M7):** al salir se guardan los directorios de las pestañas locales en
  `~/Library/Application Support/beerminal/window-state` y se reabren al iniciar
  (`session.restore = false` lo desactiva). No se restauran conexiones SSH ni el contenido.
- **Verificación de M7:** la barra de pestañas, la restauración, el guardado al salir y los
  atajos (`⌘T`, `⌘F`, `⌘P`) los ha probado el usuario en la ventana real.
- **Cerrar pestañas:** `⌘W`, la `×` y el botón central nunca cierran la ventana: al cerrar la
  única pestaña queda una nueva. La ventana se cierra con `⌘Q`, el botón rojo o cuando termina
  la shell de la última pestaña (`exit`). La barra se dibuja más alta que una fila de texto y la
  pestaña activa toma el color del terminal.
- **Historial en servidores:** la primera vez que se integra la shell de un servidor se importa
  el final de su archivo de historial (128 KB como mucho, 2000 comandos) con una consulta `tail`
  autenticada; antes el historial de un servidor empezaba vacío.
- **Sugerencia de argumentos:** si el historial no ofrece nada, tras el cursor se muestra
  atenuado el final del candidato más probable para el argumento (ruta, subcomando, rama…):
  primero los usados en comandos anteriores, luego los directorios. `→` lo acepta, un tramo de
  ruta cada vez. Funciona también en servidores, con las mismas consultas que Tab. Sin ninguna
  letra del nombre escrita solo se ofrece algo ya usado.
- **Sugerencia del historial:** `→` acepta un argumento cada vez (hasta el siguiente espacio);
  `⌥→` una palabra y `⌘→`, Fin o `⌃E` el resto entero.
- **Dependencias:** `cargo audit` avisa de `lru 0.16` (fallo de solidez en `pop`, llega por
  glyphon 0.12) y de `ttf-parser` sin mantenimiento; ninguno tiene arreglo sin cambiar de versión
  de glyphon. `webpki-roots` usa la licencia CDLA-Permissive-2.0, permitida en `deny.toml`.
- **Campana (M1):** suena la alerta del sistema (con `NSBeep`, sin lanzar ningún proceso; las
  campanas a menos de 300 ms suenan como una) y, con la ventana sin foco, el Dock pide atención.
  `bell.sound = false` la silencia. No hay campana visual.
- **Temas de otros terminales (M1):** en lugar de un importador que convierta archivos, la
  carpeta de temas admite directamente los de Alacritty (`.toml` con `[colors.*]`) y los de
  iTerm2 (`.itermcolors`, leído sin analizador de XML). Los colores que falten dan el mismo
  aviso que en un tema propio.
- **Enlaces (M1):** el enlace bajo el puntero se subraya; con `⌘` pulsada el puntero es una
  mano. No se resaltan mientras un programa captura el ratón.
- **Selección más allá del borde (M1):** arrastrando por encima o por debajo del terminal, el
  historial de pantalla se desplaza cada 50 ms, de 1 a 5 líneas según la distancia. Es el único
  temporizador del programa y solo existe mientras dura ese arrastre.
- **Sin verificar de M1:** estos cuatro puntos tienen pruebas automáticas de su lógica, pero no
  se han probado a mano en la ventana.
- **Ajustes:** `⌘,` abre un panel dentro de la ventana, con el mismo aspecto que la paleta, que
  lista todos los ajustes salvo los snippets. Cada cambio se valida con las mismas reglas que
  `config.toml`, se escribe en ese archivo y se aplica al momento. La escritura cambia solo la
  línea afectada y se comprueba analizando el resultado: si el archivo editado no equivale
  exactamente al anterior con ese único cambio (claves con punto fuera de su sección, cadenas de
  varias líneas que parecen secciones), no se escribe nada y se avisa.
- **Clave de la IA (cambia M6):** Beerminal ya no es de solo lectura con el llavero: la fila
  «IA: clave de la API» guarda en él la clave que se teclea o pega, oculta en pantalla. Se
  entrega a `security` por su entrada estándar, no como argumento (visible para otros procesos),
  y después se lee para confirmar que quedó guardada. Solo se admiten caracteres ASCII visibles
  sin comillas ni barra invertida. La clave no pasa por `config.toml`, el historial ni los logs.
- **Inicios de sesión de IA:** la fila «IA: cuenta» del panel inicia sesión en un hilo aparte y
  muestra el resultado en el panel o, si se cerró, como aviso.
  - *OpenRouter:* PKCE con vuelta a `http://localhost:<puerto>/callback`; la clave que emite va al
    llavero (cuenta `openrouter`). Cerrar sesión no la borra: se anula en openrouter.ai.
  - *ChatGPT:* «Sign in with ChatGPT» para apps de código abierto locales: registro dinámico
    (`dynamic_agent_client`, `ext_agent_host_id` como UUID aleatorio), PKCE, vuelta a
    `http://127.0.0.1:<puerto>/auth/callback`, comprobación del ID token (firma RS256 contra el
    JWKS de la configuración OpenID, `iss`, `aud`, `exp`, `nonce`) y del permiso
    `chatgpt.tokens.use.direct`. El token se renueva un minuto antes de caducar, con un candado
    para no gastar dos veces el mismo token rotatorio; si la renovación se rechaza de forma
    definitiva se borra y se pide iniciar sesión otra vez. Peticiones a `/v1/responses` con
    `store: false` y `stream: true`. Se guarda en un archivo y no en el llavero porque los JWT
    superan el límite de una línea de `security -i` (unos 4 KB, comprobado), y es lo que pide la
    guía de OpenAI. Dos ventanas de Beerminal no comparten el candado (no hay más de una hoy).
  - *Claude:* no existe un inicio de sesión de suscripción de claude.ai para terceros. Se usa la
    sesión de Claude Console de `ant` (`ant auth login --no-browser --callback-port <puerto>`,
    abriendo nosotros la página que imprime) y `ant auth print-credentials --access-token` en
    cada petición, con `Authorization: Bearer`. La clave del llavero, si existe, tiene prioridad.
    Se busca `ant` en `/opt/homebrew/bin`, `/usr/local/bin` y `~/go/bin`, porque una app abierta
    desde el Finder no hereda el `PATH` de la shell.
- **Sin verificar de los inicios de sesión:** las piezas (PKCE, servidor local, firma y claims del
  ID token, lectura del stream, archivo de sesión, `ant` simulado, flujo completo de OpenRouter
  contra un servidor local) tienen pruebas; ningún inicio de sesión se ha hecho contra los
  servicios reales, porque requiere tu cuenta. La configuración OpenID y las claves públicas de
  OpenAI sí se han consultado y coinciden con lo implementado.
- **Ventana tapada:** si macOS dice que la ventana no se ve (tapada o minimizada), no se pide otro
  fotograma: antes se reintentaba sin parar, con la CPU al 100 % y la memoria creciendo. Se
  vuelve a dibujar cuando se destapa o cuando algo cambia.
- **Ajustes probados en la ventana (2026-12-05):** ⌘, abre el panel; números con coma, error
  con texto no numérico, interruptores, tema y proveedor se guardan y se aplican al momento
  conservando los comentarios del archivo. De esa prueba salieron tres arreglos: un tema que no
  existe ya no se escribe en `config.toml` (antes se guardaba y luego avisaba); la fila «IA:
  cuenta» muestra solo el estado, corto, y las teclas van al pie del panel; guardar la clave en
  el llavero se hace en un hilo aparte, porque macOS puede pedir permiso y la ventana se
  quedaba congelada mientras tanto. También se comprobó el arrastre de una selección por
  encima del borde (se desplaza el historial), la campana en otra pestaña y el subrayado de
  enlaces.
- **Página de vuelta del navegador:** solo dice «Listo» cuando la respuesta corresponde al
  intento en curso; si el usuario cancela dice que se canceló, y una respuesta con otro `state`
  recibe un 400 y se ignora sin terminar la espera. Como si el inicio de sesión funcionó solo se
  sabe después, la página remite a Beerminal.
- **Velocidad de la IA (2026-12-08):** medido con consultas reales al plan de ChatGPT sobre cinco
  fallos de verdad, alternando la versión anterior y la nueva (10 llamadas cada una). Cambios:
  razonamiento `low` (antes el del modelo; si el modelo lo rechaza se repite la petición sin él),
  una sola conexión HTTP reutilizada entre peticiones, y respuesta en streaming: la explicación
  aparece en el panel mientras llega (`AiProvider::diagnose_streaming`; el JSON a medias se lee
  con `explanation_so_far`). Resultado: el primer texto visible llega a ~1,8 s de mediana y la
  respuesta completa pasa de ~3,5 a ~3,2 s (dentro del ruido); las respuestas son equivalentes.
  Descartado: un modelo más rápido (`gpt-6-luna`) contesta en inglés, y `verbosity: low` no
  ganaba nada. Anthropic también va en streaming; su `effort` no se ha cambiado (sin medir).
- **Barra inferior (2026-12-08):** una fila fija abajo (`status_bar.show`) con el estado de la
  IA (desactivada, lista, ofreciendo ayuda, pensando con segundos, respuesta lista), la carpeta
  con `~`, la rama de git (solo en local, leída de `.git`), atajos
  clicables (⌘P, ⌘,, ⌘F, ⌘T) y el último comando (✓/✗, código y duración, «ejecutando»
  mientras corre). Pulsar la IA abre los ajustes si está desactivada o explica el último fallo;
  pulsar un ✗ también lo explica. Cuando falta sitio se caen primero los atajos, luego la rama y
  la carpeta. El núcleo coloca las piezas (`StatusBar`). Añadidos después: un cronómetro del
  comando en marcha («● ejecutando 12 s»), un interruptor «auto: sí/no» que guarda
  `ai.automatic` en `config.toml` al pulsarlo, y una etiqueta «SSH servidor» con fondo de color
  en las sesiones remotas (la carpeta ya no lleva el servidor delante). El único temporizador
  nuevo corre mientras hay un contador en pantalla (la IA pensando o un comando en marcha) y
  redibuja una vez por segundo. Comprobada en la ventana con una demo (repo git, comando
  fallido, `sleep` cronometrado, interruptor); los clics, la espera de la IA y la etiqueta de
  SSH solo están probados en tests. `⏵` y `⇄` no están en la fuente y salían como recuadros.
- **Dependencias:** `serde_json` sube a 1.0.157 por RUSTSEC-2026-0649 y -0650 (JSON no fiable
  podía desbordar la pila).
- **Auditoría de seguridad (2026-12-08):** cinco arreglos tras revisar el proyecto entero.
  - *Comando de la IA:* si el editor no está activo y el programa no admite pegado delimitado,
    un comando de varias líneas ya no se envía (cada salto valía por un Intro y ejecutaba las
    líneas anteriores): se copia al portapapeles y se avisa. De la respuesta se quitan también
    los caracteres invisibles (marcas de dirección y de ancho cero), que permitían mostrar un
    comando distinto del que se colocaba. El aviso de comando destructivo mira todas las líneas
    y reconoce `rm -R`, rutas completas (`/usr/bin/sudo`), `>/dev/…` sin espacio y
    `bash <(curl …)`.
  - *Enlaces `file://`:* ⌘+clic ya no los abre (un `.command` o una `.app` se ejecutaban); se
    muestran en el Finder con `open -R`, y solo si nombran una ruta absoluta de esta máquina.
  - *Tab:* un `~` o `$` inicial solo se deja sin escapar si lo tecleó el usuario. Una carpeta
    llamada `~` se completa como `\~/`, no como la carpeta personal.
  - *Redacción:* la salida que va a la IA usa un redactor de texto (`redact_text`), línea a
    línea y sin sintaxis de shell: antes un `#` o un apóstrofo en la salida dejaban pasar lo
    que venía detrás. Se redacta antes de recortar. Formas nuevas, también en el historial:
    `nombre: valor` y JSON, parámetros de URL, `Authorization` entre comillas, `curl -u`,
    `mysql -p…`, `sshpass -p`, `docker login -p`, nombres acabados en `password`, `token`,
    `secret` o `_KEY`, claves PGP y más prefijos de token (Stripe, Google, AWS temporal, npm,
    Hugging Face, SendGrid). El comando de las notificaciones también pasa por la redacción.
  - *Panel de la IA:* Intro ya no aplica un cambio de archivo; hace falta `⌘Intro`, para que
    un Intro tecleado a ciegas no escriba en disco. Lo que se envía y lo que se aplica se
    leen enteros desplazando con `↑`/`↓` (antes solo se veían 10 líneas). El panel deja pasar
    los atajos de la ventana.
  - *Sin probar en la ventana:* todo lo anterior tiene pruebas automáticas; ninguno de los
    cinco se ha comprobado a mano.
- **Errores por pestaña (2026-12-08):** un fallo de la sesión de una pestaña (la shell no
  arranca al pulsar `⌘T`, o ya no admite escritura) se muestra como aviso en la última línea y
  el resto de pestañas sigue. Antes cualquier error cerraba la ventana entera. Los fallos de la
  ventana o del dispositivo gráfico siguen siendo fatales. Sin probar en la ventana.
- **Franjas de las barras (2026-12-08):** la franja de la barra de pestañas y la de la barra
  inferior se dibujan como una pieza por columna, no como un rectángulo del ancho de la ventana.
  Cada rectángulo se rasteriza en el atlas de glifos, que es cuadrado, crece hasta que cabe el
  más ancho y no encoge: una ventana de 3000 px lo llevaba a 4096×4096 (unos 16 MB). Medido en
  pantalla 1x con la ventana por defecto (900 px), tapada: 31 MB después, 31–35 MB antes (ahí
  el atlas era de 1 MB, dentro del ruido). El ahorro en Retina o maximizado está calculado,
  no medido. Comprobado en una captura que las barras siguen llegando a los bordes.
- **Hilo de la interfaz y reposo (2026-12-08):**
  - *Salida de la PTY:* el hilo lector avisa una sola vez de que la pantalla cambió y no
    vuelve a avisar hasta que la ventana toma nota; antes encolaba un evento por lectura. Una
    pestaña en segundo plano con salida continua ya no despierta la ventana.
  - *Salida del bloque:* solo se recoge (recorre el historial de pantalla) cuando el comando
    falla de una forma que se va a ofrecer explicar, no en cada comando de cada pestaña. Con
    `ai.automatic`, un `grep` sin coincidencias o un Ctrl-C ya no muestran «No hay ningún
    comando fallido que explicar».
  - *Ventana tapada:* se guarda lo que dice macOS (`Occluded`); mientras está tapada no se
    construye el fotograma ni corre el cronómetro de la barra inferior. Al destaparse se dibuja.
  - *Llavero:* el panel de ajustes se abre con lo último que se supo y consulta la clave y la
    cuenta en otro hilo; antes lanzaba `security` en el hilo de la interfaz al abrir y en cada
    cambio, y se congelaba si macOS pedía permiso.
  - *Historial:* el recorte a `history.entries` se hace también en la primera inserción de
    cada conexión; antes solo cada 200 inserciones de una misma pestaña y arranque, con lo que
    casi nunca se aplicaba.
  - *Comprobado:* con una riada de 300 000 líneas la última se dibuja y la CPU vuelve a 0,0 %.
    Tras esa riada la huella era de 67 MB con el historial de pantalla lleno: es el coste de la
    rejilla del emulador, explicado en el apartado 2. La oclusión
    y el panel de ajustes no se han probado a mano.
  - *Fuera del hilo de la interfaz (segunda tanda):* el historial se escribe en un hilo propio
    (`BackgroundHistory`): guardar un comando y su resultado solo encola, y lo encolado se termina
    al cerrar. Las preguntas al sistema de archivos pasan por `BoundedFileSystem`, que espera
    60 ms como mucho (2 s para leer un archivo) y, mientras un volumen sigue colgado, contesta
    «no se sabe» al instante. La sugerencia en línea se calcula una vez por texto de la línea, no
    en cada fotograma.
- **Ajustes por secciones:** el panel (⌘,) agrupa los ajustes bajo el nombre de su sección
  y Tab salta a la siguiente. Nuevos: `font.line_height` (1 a 2) y las líneas en blanco antes
  y después de la respuesta por separado (`blocks.lines_before_output`,
  `blocks.lines_after_output`, 0 a 3), que sustituyen a `blocks.spacing`.
- **Módulos de Starship fuera del prompt:** `prompt.hide_modules` hace que las shells nuevas usen
  una copia de la configuración de Starship del usuario con esos módulos desactivados; el
  antiguo `prompt.hide_gcloud` se sigue leyendo
  (`STARSHIP_CONFIG`). El archivo del usuario no se edita; si la copia no puede hacerse con
  seguridad, el prompt queda como estaba.
- **Importar temas:** soltar sobre la ventana un `.itermcolors` o un `.toml` de tema lo valida,
  lo copia a la carpeta `themes` y lo pone en uso (`SettingsSource::import_theme`); la paleta
  lista los temas del usuario además de los incluidos. Soltar cualquier otro archivo escribe
  su ruta entre comillas.
- **Atajos configurables:** la tabla `[keys]` de `config.toml` da otro atajo a una acción o la
  deja sin ninguno (`keys::Shortcuts`, sobre los atajos de fábrica). Command es obligatorio.
- **Distribución:** `script/dmg` construye la imagen de disco (universal con
  `BEERMINAL_UNIVERSAL=1`; firmada y notarizada si se dan `BEERMINAL_SIGN_IDENTITY` y
  `BEERMINAL_NOTARY_PROFILE`). `.github/workflows/release.yml` la publica al subir una etiqueta
  `vX.Y.Z`. Sin identidad de Apple la firma es *ad hoc*.
- **Aviso de versión nueva:** `updates.check` (apagado de fábrica) pregunta al abrir por la última
  *release* de GitHub (`UpdateChecker`, `GitHubReleases`) y lo dice en un aviso; no descarga nada.
- **Auditoría del 2026-12-24:**
  - *Ventana tapada con salida continua:* el cambio se queda sin acusar hasta que la ventana se
    ve, así que el lector de la PTY deja de despertar a la interfaz.
  - *Shell que no se puede ejecutar:* un `shell.program` (o `$SHELL`) inexistente se descarta
    con un aviso y se usa la siguiente; una pestaña restaurada que no abre se omite.
  - *Importación del historial de zsh:* se lee solo el final del archivo (8 MB); si no se pudo
    leer no se anota como importado y se reintenta en el siguiente arranque. Tras cada comando
    ya no se pregunta a la base de datos si el host está importado.
  - *Historial:* una sola conexión y un solo hilo para todas las pestañas y paneles.
  - *Cierre de un terminal:* la espera a que la shell termine ocurre en un hilo aparte.
  - *Fuentes:* una familia distinta de Menlo carga solo los archivos cuyo nombre empieza como
    ella (y todas las del sistema solo si así no aparece). Se añade Hiragino Sans GB de reserva
    para chino, japonés y coreano.
  - *Editor:* el deshacer tiene tope también al borrar; las flechas arriba y abajo cuentan
    caracteres visibles, no puntos de código.
  - *Salida que va a la IA:* las líneas partidas por el ancho de la ventana se unen y los
    caracteres anchos no llevan un espacio detrás.
  - *Guardado:* un `config.toml` que es un enlace simbólico sigue siéndolo; se escribe el
    archivo al que apunta. Las tuberías con nombre no se abren.
  - *Inicio de sesión:* las direcciones de claves y de revocación de ChatGPT deben ser de
    `auth.openai.com`; `ant` tiene 30 s para dar el token.
  - *Redacción:* contraseñas de `zip`, `unzip` y `7z`, firmas de direcciones prefirmadas y
    tokens de Google OAuth, Shopify, DigitalOcean y webhooks.
  - *Llavero:* la aplicación firmada usa Security.framework (crate `security-framework`, la
    única dependencia nueva) y guarda las claves como ítems suyos; `script/bundle` se lo dice
    al compilar (`BEERMINAL_SIGNED`) cuando firma con una identidad. Comprobado con una clave
    de prueba: la herramienta `security` ya no la obtiene sin que macOS pregunte.
  - *Deuda saldada después:* el orden de pestañas y paneles vive en un tipo propio sin
    interfaz (`Lineup`), probado con letras; `emulator.rs` y `chatgpt/mod.rs` se repartieron
    por conceptos; las pestañas se guardan según cambian y no solo al salir; el nonce de bash
    ya no va dentro de `PS1`.
  - *Después (2):* la campana suena con `NSBeep` dentro del propio proceso (crate
    `objc2-app-kit`, que ya estaba en el árbol por `arboard`) en vez de lanzar `osascript`;
    `running.rs` y `status.rs` se repartieron (`launch.rs`, `status_pieces.rs`). Medida la
    búsqueda (⌘F) sin coincidencia, optimizada, a 200 columnas: 110 ms con el historial al
    máximo (100 000 líneas) y unos 5 ms con el de fábrica (5 000); se deja como está.
  - *Dependencias:* quedan dos avisos sin arreglo posible hoy, ambos por `glyphon` 0.12 (la
    última): `lru` 0.16 (RUSTSEC-2026-0253) y `ttf-parser` sin mantenimiento.
- **Icono:** una jarra de cerveza con un prompt en el cristal, dibujada con formas en
  `script/icon.swift`. `script/icon` genera `assets/Beerminal.icns`, que se guarda en el
  repositorio y `script/bundle` copia a la aplicación.
- **Nombre:** el programa se presenta como «🍺 Beerminal» (título de la ventana y nombre de la
  aplicación). El ejecutable y las carpetas siguen siendo `beerminal`; el identificador de la
  aplicación es `net.ruvelro.beerminal`.
- **Mensajes:** los avisos de configuración mezclan español con el detalle del error en inglés.

## 10. Preguntas abiertas

1. **Posición del editor:** en línea tras tu prompt (propuesta) o caja fija abajo como Warp.
2. **Proveedor y modelo de IA por defecto.**
3. **Licencia del proyecto:** resuelta: MIT (`LICENSE`, `Cargo.toml`); todo el código es propio.
4. **Compatibilidad:** versión mínima de macOS y si se soporta Intel además de Apple Silicon.
5. **Redacción en el historial:** activada por defecto (propuesta) o solo al enviar a la IA.
7. **Arranque:** resuelta el 2026-12-01: el primer fotograma tarda unos 157 ms y casi todo es
   AppKit y winit (ver el desglose en la sección 2); un renderizador distinto no lo cambiaría.
6. **Orden de M7:** si las pestañas y paneles deben adelantarse a M1–M2 para poder usarlo a diario antes.

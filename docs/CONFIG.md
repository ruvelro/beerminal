# 🍺 Configuración de Beerminal

Todo es opcional: sin archivos, Beerminal usa los valores por defecto.

## Ajustes (⌘,)

`⌘,` abre el panel de ajustes dentro de la ventana, con todas las opciones de `config.toml`
menos los snippets. También está en la paleta (`⌘P`).

| Tecla | Acción |
|---|---|
| ↑ / ↓ | Elegir un ajuste |
| Intro o espacio | Cambiarlo: los de sí/no y los de lista cambian al momento; los de texto y número se escriben y se guardan con Intro |
| Esc | Cancelar lo que se está escribiendo; si no, cerrar el panel |
| ⌘V | Pegar en el valor que se está escribiendo |

Cada cambio se guarda al momento en `config.toml` y se aplica sin reiniciar. Solo se toca la
línea de ese ajuste: tus comentarios y el resto del archivo quedan como estaban. Dejar vacío un
ajuste opcional (shell, modelo y dirección de la IA) lo devuelve a su valor por defecto.

La fila «IA: clave de la API» guarda la clave en el llavero de macOS, nunca en `config.toml`.
Mientras la escribes o la pegas solo se ven puntos.

## Archivos

| Qué | Dónde |
|---|---|
| Configuración | `~/.config/beerminal/config.toml` |
| Temas propios | `~/.config/beerminal/themes/<nombre>.toml` |

Los cambios se aplican cuando la ventana recupera el foco, sin reiniciar. Si una
entrada no es válida se ignora, se usa su valor por defecto y aparece un aviso en
la última línea de la ventana (desaparece al pulsar una tecla).

La variable de entorno `BEERMINAL_CONFIG_DIR` cambia la carpeta de configuración.

## config.toml

```toml
[font]
family = "Menlo"        # nombre de la fuente
size = 14               # de 6 a 72
line_height = 1.2       # alto de cada línea, de 1 a 2 veces el tamaño de la letra

[window]
padding = 8             # margen alrededor del texto, de 0 a 64

[scrollback]
lines = 5000            # hasta 100000; se aplica a las sesiones nuevas. Cada línea ocupa
                        # memoria según el ancho de la ventana (ver abajo)

[blocks]
lines_before_output = 1 # líneas en blanco entre el comando y su respuesta, de 0 a 3
lines_after_output = 1  # líneas en blanco entre la respuesta y el siguiente prompt, de 0 a 3
                        # las dos se aplican a las sesiones nuevas

[prompt]
hide_modules = ""       # módulos de Starship que no quieres en el prompt, con comas:
                        # "gcloud, aws, kubernetes". Se aplica a las sesiones nuevas

[theme]
name = "beerminal-dark" # tema fijo
follow_system = false   # true: usa `dark` o `light` según el modo de macOS
dark = "beerminal-dark"
light = "beerminal-light"

[paste]
confirm = true          # preguntar antes de pegar varias líneas o caracteres de control

[shell]
program = "/bin/zsh"    # ruta absoluta; por defecto, tu shell de inicio de sesión
integration = true      # bloques y códigos de salida (zsh y bash); no toca tus dotfiles

[ssh]
integration = "ask"     # integrar la shell de los servidores: "ask", "always" o "never"

[ai]
provider = "none"       # "anthropic", "openai" (o compatible), "ollama", "openrouter" o "chatgpt"; "none" lo desactiva
model = "claude-opus-5-5"   # opcional con anthropic, openrouter y chatgpt; obligatorio con los demás
endpoint = "https://..."    # opcional; https salvo en localhost; sin usuario@ en la dirección
automatic = false       # true: explicar cada fallo sin pulsar ⌘I

[editor]
enabled = true          # editar la línea en Beerminal (historial, resaltado); false: zsh clásico

[history]
redact = true           # ocultar secretos (tokens, contraseñas) antes de guardar
entries = 20000         # comandos guardados por servidor, de 100 a 1000000

[notify]
after_seconds = 10      # avisar al acabar comandos así de largos si no estás mirando; 0: nunca

[bell]
sound = true            # sonido de alerta de macOS cuando un programa hace sonar la campana

[session]
restore = true          # reabrir las pestañas (y sus directorios) de la última vez

[updates]
check = false           # true: al abrir, pregunta a GitHub si hay una versión nueva y avisa.
                        # Es lo único que Beerminal envía por su cuenta; no instala nada

[tabs]
always_show_bar = true  # false: ocultar la barra de pestañas mientras solo haya una

[status_bar]
show = true             # barra inferior: IA (y su interruptor «auto»), SSH, carpeta, rama, atajos y último comando

[snippets]              # comandos guardados para la paleta (⌘P); {{hueco}} se pregunta al usarlo
desplegar = "git push && ssh {{servidor}} ./deploy.sh {{rama}}"
```

El historial de pantalla es lo que más memoria gasta: cada línea guardada ocupa una fila entera
del ancho de la ventana, tenga el texto que tenga. Con 110 columnas son unos 3 KB por línea, es
decir, unos 15 MB por pestaña con las 5 000 líneas llenas; con una ventana el doble de ancha, el
doble. Súbelo si quieres más historial y bájalo si abres muchas pestañas.

Temas incluidos: `beerminal-dark`, `beerminal-light`, `dracula`, `solarized-dark`.

## Temas propios

Un archivo `~/.config/beerminal/themes/mitema.toml` se usa con `name = "mitema"`.
El nombre solo admite minúsculas, dígitos, `-` y `_`. Un tema propio con el mismo
nombre que uno incluido lo sustituye.

```toml
foreground = "#d8dce4"
background = "#16181d"
cursor     = "#f2b134"
selection  = "#33415a"
# 16 colores ANSI: los 8 normales y los 8 brillantes
ansi = [
  "#2a2e37", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#b8bec9",
  "#5c6370", "#f08a91", "#b1d994", "#f0d399", "#82c2f5", "#d797ea", "#7ccdd7", "#f2f4f8",
]
```

### Temas de Alacritty y de iTerm2

La forma rápida: **arrastra el archivo del tema a la ventana** (`.itermcolors`, o un `.toml` de
Alacritty o de Beerminal). Se comprueba, se copia a tu carpeta `themes` con un nombre sacado del
del archivo (`Solarized Dark.itermcolors` → `solarized-dark`) y pasa a ser el tema en uso. No se
copia nada que no sea un tema válido, ni se pisa otro tema tuyo con el mismo nombre. La paleta
(`⌘P`) lista también tus temas. A mano funciona igual:

No hace falta convertirlos: copia el archivo a `~/.config/beerminal/themes/` con un nombre
válido y úsalo por ese nombre.

| Origen | Archivo | Ejemplo |
|---|---|---|
| Alacritty | `.toml` con las secciones `[colors.primary]`, `[colors.normal]` y `[colors.bright]` | `themes/gruvbox.toml` → `name = "gruvbox"` |
| iTerm2 | `.itermcolors` | `themes/nord.itermcolors` → `name = "nord"` |

Si el tema no trae color de cursor se usa el del texto, y si no trae color de selección se
calcula a partir del fondo y el texto. Si existen `nombre.toml` y `nombre.itermcolors`, gana el
`.toml`.

## Atajos

| Atajo | Acción |
|---|---|
| ⌘C / ⌘V | Copiar la selección / pegar |
| ⌘+ / ⌘− / ⌘0 | Aumentar, reducir o restablecer el tamaño de letra |
| ⌘T | Pestaña nueva, en el directorio de la actual |
| ⌃Tab / ⌃⇧Tab · ⇧⌘] / ⇧⌘[ | Pestaña siguiente / anterior |
| ⌘D / ⇧⌘D | Dividir el panel actual: otro terminal a su derecha / debajo |
| ⌘] / ⌘[ | Panel siguiente / anterior (o un clic en él). La línea entre paneles se arrastra |
| ⌘1 … ⌘9 | Ir a la pestaña con ese número (también con clic en la barra) |
| ⌘W | Cerrar la pestaña (o el panel con el teclado); si es la única, queda una nueva |
| Clic en `+` / en `×` / botón central | Pestaña nueva / cerrar esa pestaña |
| ⌘F | Buscar en la salida: Intro anterior, ⇧Intro siguiente, Esc cerrar |
| ⌘P | Paleta de comandos: snippets, conexiones SSH recientes, acciones y temas |
| ⌘, | Ajustes |
| ⌘I | Explicar con IA el último comando fallido |
| ⌥⌘Z | Deshacer el último cambio de archivo aplicado por la IA |
| ⇧Re Pág / ⇧Av Pág | Recorrer el historial de pantalla |
| ⌘+clic | Abrir un enlace `http` o `https` en el navegador. Un enlace `file` solo se muestra en el Finder, nunca se abre (abrir un script lo ejecutaría). El enlace se subraya al pasar el ratón por encima y, con ⌘ pulsada, el puntero cambia a una mano |
| Doble / triple clic | Seleccionar palabra / línea |
| ⇧+arrastrar | Seleccionar texto aunque el programa capture el ratón |
| Arrastrar más allá del borde | La selección sigue y el historial de pantalla se desplaza, más rápido cuanto más lejos |

### Cambiar los atajos

En `config.toml`, una línea por acción en la tabla `[keys]`. Se aplican al guardar el archivo.

```toml
[keys]
new_tab = "cmd+shift+n"   # la acción deja de responder a ⌘T
split_right = "cmd+e"
find = ""                  # sin atajo
```

- **Acciones:** `copy`, `paste`, `close`, `new_tab`, `next_tab`, `previous_tab`, `split_right`,
  `split_down`, `next_pane`, `previous_pane`, `find`, `palette`, `settings`, `diagnose`,
  `undo_patch`, `zoom_in`, `zoom_out`, `zoom_reset`. `⌘1`…`⌘9` no se cambian.
- **Teclas:** modificadores `cmd`, `ctrl`, `alt` (u `opt`) y `shift`, y después un carácter o
  `enter`, `tab`, `space`, `backspace`, `delete`, `escape`, `up`, `down`, `left`, `right`, `home`,
  `end`, `pageup`, `pagedown`, `f1`…`f12`. `cmd` es obligatorio, para no quitarle teclas a los
  programas del terminal.
- Si das a una acción el atajo de otra, gana la tuya y la otra se queda sin él.
- La paleta y la barra inferior muestran el atajo vigente; algunos avisos (`⌘I`, `⌥⌘Z`,
  `⌘Intro`) siguen nombrando el original.

## Editor de línea e historial

Con zsh, la línea se edita en Beerminal. El historial se guarda en
`~/Library/Application Support/beerminal/history.db`, separado por usuario y servidor; la
primera vez importa los 5 000 comandos más recientes de tu `~/.zsh_history`.

| Atajo | Acción |
|---|---|
| ↑ / ↓ | Recorrer el historial; si hay texto escrito, solo lo que empieza por él |
| → | Aceptar el siguiente argumento de la sugerencia atenuada (⌥→: solo una palabra). La sugerencia sale del historial o, si no hay, de las rutas y subcomandos más probables |
| Fin, ⌘→ o ⌃E | Aceptar la sugerencia entera |
| ⌃R | Buscar en el historial (Intro coloca el comando sin ejecutarlo) |
| ⌘⌫ | Sobre una entrada del historial o de la búsqueda: borrarla para siempre |
| ⇧Intro | Salto de línea sin ejecutar |
| ⌘Z / ⇧⌘Z | Deshacer / rehacer |
| ⌥← ⌥→ · ⌘← ⌘→ | Moverse por palabras · inicio y fin de línea |
| ⌥⌫ · ⌃K · ⌃U | Borrar palabra · hasta el final · hasta el inicio |
| Tab | Autocompletar; con varios candidatos abre un menú (Tab/⇧Tab o ↑/↓, Intro acepta, Esc cancela) |
| Esc y otras teclas no reconocidas | Pasan la línea al editor de zsh |

Tab completa comandos, archivos y carpetas, variables (`$…`), ramas, etiquetas y remotos de
git, hosts de `~/.ssh/config` y `known_hosts`, objetivos del `Makefile`, scripts de
`package.json`, y subcomandos y opciones de git, docker, cargo, npm y brew. Si beerminal no
tiene nada que ofrecer, Tab pasa la línea al autocompletado de zsh.

Un comando que empieza por espacio no se guarda. Si una línea tiene comillas sin cerrar,
Intro añade una línea en vez de ejecutar.

Colores: comando válido en verde, desconocido en rojo, opciones en cian, cadenas en
amarillo, variables en magenta, operadores en azul y rutas existentes subrayadas. Salen de
los colores ANSI del tema.

## Servidores (SSH)

Al ejecutar `ssh servidor` de forma interactiva, Beerminal pregunta la primera vez si integrar
la shell de ese servidor (Intro: sí, Esc: no) y recuerda la respuesta. Con la integración, en el
servidor tienes lo mismo que en local: bloques, editor, resaltado, historial y Tab, que
consulta los archivos y ramas de git del propio servidor.

El historial de cada servidor se guarda aparte, en tu Mac, y solo aparece cuando estás
conectado a él. No se instala nada en el servidor; con zsh remoto se usa un directorio
temporal que se borra al arrancar. Funciona con bash y zsh remotos; con otras shells la
conexión es un `ssh` normal. Los comandos directos (`ssh servidor uptime`), los túneles
(`-N`, `-L` sin shell) y `scp` no se tocan.

## Explicar errores con IA

Desactivado por defecto. Para usarlo, abre los ajustes (`⌘,`), elige el proveedor en «IA:
proveedor» y, según el proveedor, pega su clave en «IA: clave de la API» o inicia sesión en «IA:
cuenta» (Intro abre el navegador; `⌫` cierra la sesión donde se puede).

| Proveedor | Cómo se identifica | Quién paga |
|---|---|---|
| `anthropic` | Clave del llavero o, si no hay, la sesión de Claude Console de [`ant`](https://platform.claude.com/docs/en/cli-sdks-libraries/cli/quickstart) | Tu organización de Console |
| `openai` | Clave del llavero (opcional con servidores locales compatibles) | Tu cuenta de la API |
| `openrouter` | Clave del llavero o «Conectar con OpenRouter», que crea una clave tuya y la guarda en el llavero | Tus créditos de OpenRouter |
| `chatgpt` | «Continue with ChatGPT»: inicio de sesión con tu cuenta | Tu plan de ChatGPT (Plus, Pro…) |
| `ollama` | Nada: es local | Nadie |

- **Claude:** Anthropic no permite que otras aplicaciones usen una suscripción de claude.ai; lo
  que ofrece es iniciar sesión en Claude Console. Instala `ant` (`brew install
  anthropics/tap/ant`) y pulsa Intro en «IA: cuenta»: Beerminal lanza `ant auth login`, abre la
  página en tu navegador y `ant` guarda y renueva la sesión. Beerminal le pide un token en cada
  petición y nunca lee sus archivos. Para cerrar la sesión, `ant auth logout` (afecta a todo lo
  que use `ant`, incluido Claude Code si inició sesión en Console sin clave).
- **ChatGPT:** usa el inicio de sesión de OpenAI para aplicaciones de código abierto locales. La
  primera vez registra Beerminal en tu cuenta y te pide permiso para usar tu plan. Las peticiones
  van a la API pública de respuestas sin guardarse en OpenAI (`store: false`). Sin `ai.model` se
  usa el primer modelo que ofrece tu cuenta. Si llegas al límite de uso del plan para apps, lo
  verás en ChatGPT → Ajustes → Uso.
- **OpenRouter:** sin `ai.model` elige el modelo `openrouter/auto`. Las peticiones se identifican
  como «Beerminal».

Las claves se guardan en el llavero de macOS, con la cuenta `anthropic`, `openai` u
`openrouter`. La aplicación firmada las guarda bajo el servicio `net.ruvelro.beerminal`, como
ítems suyos: si otro programa las pide, macOS te pregunta antes. Las que una versión anterior
dejó bajo el servicio `beerminal` se pasan solas la primera vez que hacen falta.

Una compilación propia sin identidad de firma (`script/bundle` a secas) sigue usando el servicio
`beerminal` a través de la herramienta `security`, y solo en ella sirve guardarlas a mano:

```bash
security add-generic-password -s beerminal -a anthropic -w
```

La sesión de ChatGPT se guarda en `~/Library/Application Support/beerminal/chatgpt.json`, legible
solo por tu usuario, como indica la guía de OpenAI. Al cerrarla se revoca en OpenAI y se borra.

Cuando un comando falla aparece `✗ código N · ⌘I: explicar con IA`. Al pulsar `⌘I`:

- La primera vez con cada proveedor ves exactamente lo que se va a enviar y decides (`⌘Intro` o Esc; un Intro a secas no envía nada).
- La respuesta explica el fallo y puede proponer **un comando**, que Intro coloca en la línea sin
  ejecutarlo, o **un cambio en un archivo** del proyecto, que `⌘Intro` aplica y `⌥⌘Z` deshace.
  Intro a secas nunca escribe en disco.
- Lo que se va a enviar y el cambio propuesto se leen enteros con `↑`/`↓` y Re Pág/Av Pág. Los
  atajos de la ventana (`⌘T`, `⌘W`, `⌘,`…) siguen funcionando con el panel abierto.
- Los secretos se ocultan antes de enviar nada, y los cambios de archivo nunca salen del
  directorio en el que falló el comando.
- Si el comando propuesto tiene varias líneas y la shell no admite pegado delimitado (bash 3.2),
  no se coloca: se copia al portapapeles, porque colocarlo ejecutaría sus primeras líneas.

## Pestañas, erratas y avisos

- La barra de pestañas tiene un botón `+` a la izquierda y todas las pestañas miden lo mismo. Un `•` junto al nombre indica que en esa
  pestaña ha terminado un comando o hay una pregunta esperando.
- Si escribes mal un comando (`gti status`) y hay una corrección clara, el siguiente prompt la
  muestra en gris y pregunta «¿Querías decir…?» en la última línea: `→` la acepta, cualquier otra
  tecla la descarta. También en los servidores, con los comandos de su shell. Entre candidatos igual
  de cercanos gana el que tiene las mismas letras en otro orden. No se usa IA ni se ejecuta nada.
- Cuando un comando sencillo termina bien, el siguiente prompt ofrece en gris el paso que suele
  venir después: `→` lo escribe en la línea (no lo ejecuta), cualquier otra tecla lo descarta.
  - `mkdir carpeta`, `git init carpeta`, `cargo new carpeta` → `cd carpeta`
  - `git clone url [carpeta]` → `cd` a la carpeta creada
  - `git add …` → `git commit`, y `git commit …` → `git push` (no tras `--amend`)
  - `python3 -m venv .venv` → `source .venv/bin/activate`
  - `chmod +x archivo` → `./archivo`

  Los nombres se repiten tal como los escribiste, con sus comillas. No se ofrece nada si la línea
  tenía algo más que ese comando (`&&`, `;`, `|`, `$…`) o una opción que Beerminal no conoce.
- La respuesta de cada comando queda separada por líneas en blanco arriba y abajo
  (`blocks.lines_before_output` y `blocks.lines_after_output`; con 0 no se deja ninguna). Las pone
  Beerminal, no la shell: necesita la integración, vale igual en los servidores, y un comando que
  no imprime nada deja solo las de arriba. Si tu prompt ya añade la suya (`add_newline` de
  Starship), pon a 0 la de abajo. El antiguo `blocks.spacing = true|false` se sigue leyendo y
  equivale a poner las dos a 1 o a 0.
- `prompt.hide_modules` solo afecta a Starship (los nombres son los de sus módulos: `gcloud`
  es el «on ☁️», `aws`, `kubernetes`, `nodejs`, `python`, `docker_context`…). Tu `starship.toml` no se toca: Beerminal guarda
  una copia con esos módulos desactivados en `~/Library/Application Support/beerminal/shell/` y
  la indica a sus shells con `STARSHIP_CONFIG`; la copia se rehace al abrir cada pestaña. No tiene
  efecto si tu `.zshrc` define `STARSHIP_CONFIG` por su cuenta, ni en los servidores.
- Todo el texto usa un mismo tamaño de letra: la pantalla es una rejilla de celdas iguales, así
  que la línea del comando y su respuesta no pueden tener tamaños distintos. Lo que las separa es
  `font.line_height` (aire entre líneas) y las líneas en blanco de arriba.
- Cuando un programa hace sonar la campana suena la alerta de macOS (`bell.sound = false` la
  silencia); si la ventana está en segundo plano, el icono del Dock pide atención, y si es otra
  pestaña, se marca con `•`.
- Los comandos largos avisan con una notificación de macOS al terminar si la ventana no tiene el
  foco o estás en otra pestaña.
- Se recuerdan las pestañas y sus directorios (no las conexiones SSH), según cambian: también
  si la aplicación se cierra a la fuerza.

## Diagnóstico

`BEERMINAL_TRACE=1` escribe en stderr el tiempo hasta el primer fotograma.

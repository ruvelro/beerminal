# Configuración de Beerminal

Todo es opcional: sin archivos, Beerminal usa los valores por defecto.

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
size = 13               # de 6 a 72

[window]
padding = 6             # margen alrededor del texto, de 0 a 64

[scrollback]
lines = 10000           # hasta 100000; se aplica a las sesiones nuevas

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
provider = "none"       # "anthropic", "openai" (o compatible) u "ollama"; "none" lo desactiva
model = "claude-opus-5-5"   # opcional con Anthropic; obligatorio con los demás
endpoint = "https://..."    # opcional; https salvo en localhost
automatic = false       # true: explicar cada fallo sin pulsar ⌘I

[editor]
enabled = true          # editar la línea en Beerminal (historial, resaltado); false: zsh clásico

[history]
redact = true           # ocultar secretos (tokens, contraseñas) antes de guardar
entries = 20000         # comandos guardados por servidor, de 100 a 1000000
```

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

## Atajos

| Atajo | Acción |
|---|---|
| ⌘C / ⌘V | Copiar la selección / pegar |
| ⌘+ / ⌘− / ⌘0 | Aumentar, reducir o restablecer el tamaño de letra |
| ⌘W | Cerrar la ventana |
| ⌘I | Explicar con IA el último comando fallido |
| ⌥⌘Z | Deshacer el último cambio de archivo aplicado por la IA |
| ⇧Re Pág / ⇧Av Pág | Recorrer el historial de pantalla |
| ⌘+clic | Abrir un enlace `http`, `https` o `file` |
| Doble / triple clic | Seleccionar palabra / línea |
| ⇧+arrastrar | Seleccionar texto aunque el programa capture el ratón |

## Editor de línea e historial

Con zsh, la línea se edita en Beerminal. El historial se guarda en
`~/Library/Application Support/beerminal/history.db`, separado por usuario y servidor; la
primera vez importa los 5 000 comandos más recientes de tu `~/.zsh_history`.

| Atajo | Acción |
|---|---|
| ↑ / ↓ | Recorrer el historial; si hay texto escrito, solo lo que empieza por él |
| → o Fin | Aceptar la sugerencia atenuada (⌥→ acepta una palabra) |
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

Desactivado por defecto. Para usarlo, elige un proveedor en `[ai]` y, si necesita clave,
guárdala tú en el llavero de macOS (Beerminal solo la lee):

```bash
security add-generic-password -s beerminal -a anthropic -w
```

La cuenta (`-a`) es `anthropic` u `openai`. Ollama no usa clave.

Cuando un comando falla aparece `✗ código N · ⌘I: explicar con IA`. Al pulsar `⌘I`:

- La primera vez con cada proveedor ves exactamente lo que se va a enviar y decides (Intro o Esc).
- La respuesta explica el fallo y puede proponer **un comando**, que Intro coloca en la línea sin
  ejecutarlo, o **un cambio en un archivo** del proyecto, que Intro aplica y `⌥⌘Z` deshace.
- Los secretos se ocultan antes de enviar nada, y los cambios de archivo nunca salen del
  directorio en el que falló el comando.

## Diagnóstico

`BEERMINAL_TRACE=1` escribe en stderr el tiempo hasta el primer fotograma.

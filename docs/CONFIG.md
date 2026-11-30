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
integration = true      # bloques y códigos de salida (solo zsh); no toca tus dotfiles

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

## Diagnóstico

`BEERMINAL_TRACE=1` escribe en stderr el tiempo hasta el primer fotograma.

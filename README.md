# 🍺 Beerminal

Terminal nativo para macOS, escrito en Rust. Se comporta como un terminal clásico y añade un
puñado de funciones de productividad, con el menor consumo posible de CPU y memoria.

- **Terminal primero:** vim, htop, ssh o tmux funcionan como en cualquier otro terminal.
- **Reposo gratis:** sin actividad no se redibuja ni se despierta ningún hilo (0 % de CPU, unos 33 MB de RAM).
- **Local:** sin cuenta propia, sin nube y sin telemetría.
- **Seguro por defecto:** nada se ejecuta, se escribe en disco ni sale por red sin que tú lo pidas.

## Qué ofrece

- Editor de línea propio con resaltado de sintaxis, deshacer y multilínea, respetando tu prompt.
- Historial por servidor con búsqueda, sugerencias atenuadas y borrado definitivo de entradas.
- Autocompletado con Tab de comandos, rutas, ramas de git, hosts SSH, objetivos de `make` y scripts de npm.
- Sesiones SSH integradas: lo mismo que en local, sin instalar nada en el servidor.
- Explicación de errores con IA bajo demanda (Anthropic, OpenAI o compatibles, OpenRouter, tu plan de ChatGPT u Ollama), con inicio de sesión en el navegador donde se puede y los secretos ocultos antes de enviar.
- Pestañas, búsqueda en la salida, paleta de comandos, snippets, corrección de erratas y avisos al terminar comandos largos.
- Temas propios, de Alacritty o de iTerm2.
- Panel de ajustes con `⌘,`: todo se configura sin salir de la ventana.

Funciona con zsh y bash. Solo se construye y se prueba en macOS.

## Compilar

Hace falta Rust 1.85 o posterior.

```bash
script/bundle
```

```bash
open target/Beerminal.app
```

`script/check` pasa el formato, los lints, las pruebas y las auditorías de dependencias. En GitHub
se ejecuta en macOS con cada pull request y cada cambio en `main`.

## Documentación

- [Configuración, temas y atajos](docs/CONFIG.md)
- [Especificación, arquitectura y decisiones](docs/SPEC.md)

## Licencia

[MIT](LICENSE)

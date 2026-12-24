# 🍺 Beerminal

Terminal nativo para macOS, escrito en Rust. Se comporta como un terminal clásico y añade un
puñado de funciones de productividad, con el menor consumo posible de CPU y memoria.

- **Terminal primero:** vim, htop, ssh o tmux funcionan como en cualquier otro terminal.
- **Reposo gratis:** sin actividad no se redibuja ni se despierta ningún hilo (0 % de CPU, unos 33 MB de RAM). Mientras un comando sigue en marcha, la barra inferior actualiza su cronómetro una vez por segundo (por minuto pasada una hora).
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

## Instalar y publicar

`script/dmg` deja en `target/` una imagen `Beerminal-<versión>.dmg` (y su suma SHA-256) para
arrastrar la aplicación a Aplicaciones. Con `BEERMINAL_UNIVERSAL=1` sirve para Apple Silicon e
Intel.

Al subir una etiqueta `vX.Y.Z` que coincida con la versión de `Cargo.toml`, GitHub construye la
imagen y la publica en *Releases*.

Sin una cuenta de desarrollador de Apple la firma es *ad hoc*: en otro Mac, la primera vez hay que
abrirla con clic derecho → Abrir (o permitirla en Ajustes del Sistema → Privacidad y seguridad).
Con una identidad «Developer ID Application» en el llavero, la imagen sale firmada y notarizada:

```bash
BEERMINAL_SIGN_IDENTITY="Developer ID Application: Nombre (EQUIPO)" BEERMINAL_NOTARY_PROFILE=beerminal script/dmg
```

El perfil se guarda una vez con `xcrun notarytool store-credentials beerminal`; las credenciales
se quedan en el llavero, nunca en el repositorio.

Con el perfil, `script/dmg` notariza primero la aplicación y le grapa el recibo, luego hace lo
mismo con la imagen y termina preguntando a Gatekeeper (`spctl`) si las acepta. El flujo de
*Releases* de GitHub no tiene el certificado: lo que publica va con firma *ad hoc*; la imagen
firmada se construye en el Mac que tiene la identidad.

El aviso de versión nueva está apagado de fábrica (`updates.check`, en Ajustes).

## Documentación

- [Configuración, temas y atajos](docs/CONFIG.md)
- [Especificación, arquitectura y decisiones](docs/SPEC.md)

## Licencia

[MIT](LICENSE)

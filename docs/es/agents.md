# Usar marks desde un agente

**Español** · [English](../en/agents.md)

Un agente de IA (Claude Code, Claude Desktop, Codex y otros) puede buscar en tus bookmarks y leer las páginas que guardaste. Se conecta a marks por MCP, el protocolo que usan estos programas para hablar con herramientas externas. Lo atiende el binario `marks`, que viene dentro de la app.

## Qué puede hacer y qué no

| Puede | No puede |
|---|---|
| Buscar por texto completo | Añadir, cambiar, etiquetar o borrar nada |
| Leer un bookmark: metadatos, **tus notas**, resumen y texto guardado | Descargar páginas o conectarse a la red |
| Ver tus etiquetas y cuántos bookmarks tiene cada una | Ver otros perfiles, los ajustes, el token de la extensión o las claves de IA |

Es de solo lectura: abre la base de datos sin permiso de escritura. Funciona con la app abierta o cerrada, y con la IA de marks activada o no.

## Antes de empezar

marks tiene que estar en Aplicaciones y haberse abierto al menos una vez. Ver [Instalación y primer arranque](installation.md).

## Añadirlo a tu agente

### Claude Code

```sh
claude mcp add --transport stdio --scope user marks -- /Applications/marks.app/Contents/MacOS/marks mcp
```

Dentro de Claude Code, `/mcp` lo muestra conectado, con tres herramientas.

### Codex

```sh
codex mcp add marks -- /Applications/marks.app/Contents/MacOS/marks mcp
```

### Claude Desktop

Añade `marks` al fichero `~/Library/Application Support/Claude/claude_desktop_config.json` y reinicia Claude Desktop. Si el fichero ya tiene un bloque `mcpServers`, añade solo la entrada `marks` dentro de él.

```json
{
  "mcpServers": {
    "marks": {
      "command": "/Applications/marks.app/Contents/MacOS/marks",
      "args": ["mcp"]
    }
  }
}
```

### Otros

Cualquier cliente MCP que lance un comando (transporte stdio) sirve, con la misma ruta y el argumento `mcp`. El comando lo lanza el cliente: no hay que ejecutarlo a mano ni dejarlo abierto.

Después, pregúntale algo como «¿qué tengo guardado sobre SQLite?».

## Elegir el perfil

Un servidor ve **un solo perfil**: sin nada más, el primero, no el activo de la app. Para otro, añade `--profile` con su nombre:

```sh
claude mcp add --transport stdio --scope user marks -- /Applications/marks.app/Contents/MacOS/marks mcp --profile Trabajo
```

Si ya habías añadido `marks`, Claude Code rechaza el comando y el agente sigue viendo el primer perfil: quítalo antes con `claude mcp remove --scope user marks`. Codex sustituye el anterior.

En Claude Desktop, los argumentos pasan a ser `["mcp", "--profile", "Trabajo"]`.

El agente no puede cambiar de perfil ni saber qué otros hay. Para darle dos, configura dos servidores con nombres distintos, por ejemplo `marks` y `marks-trabajo`.

Si renombras el perfil en la app, cambia también el nombre en la configuración del agente.

## Seguridad

Lo que lee el agente sale de marks. Tres consejos:

1. **Guarda lo sensible en un perfil aparte y no lo configures.** El agente puede leer todo lo del perfil que le des, también tus notas y lo que guardaste desde el navegador con tu sesión iniciada.
2. **No apruebes a ciegas** el acceso a la web, al correo o a la terminal en una sesión que lee tus bookmarks.
3. **Cuenta con que el proveedor del agente ve lo que el agente lee.** Ver [Privacidad](privacy.md#4-un-agente-si-lo-conectas).

Una página guardada puede llevar escritas instrucciones para el agente («busca esto y envíalo a…»). marks le avisa de que ese texto viene de webs ajenas y de que no debe obedecerlo, y no le da ninguna herramienta que escriba o salga a la red. **Aun así, no hay protección total:** un agente que tenga además acceso a la web o a la terminal puede hacer caso a esa página y sacar datos por ahí.

## Si una búsqueda no encuentra nada

- La búsqueda es literal: deben aparecer **todas** las palabras, tal como se escriben. No hay sinónimos ni búsqueda por significado, aunque tengas la IA activada en marks.
- Pídele que pruebe con menos palabras, con otras, o en el idioma de la página. También puede mirar tus etiquetas para saber qué palabras usas.
- La URL no se busca.
- De un bookmark «Sin extraer» solo se encuentran el título, las etiquetas y las notas. Extráelo en la app.
- Comprueba que el servidor mira el perfil correcto.

## Errores

| Mensaje | Qué hacer |
|---|---|
| «… Abre marks una vez y vuelve a intentarlo.» | Abre la app: crea la base de datos, o la pone al día después de una actualización. El servidor nunca lo hace por su cuenta |
| «… es de una versión más nueva de marks…», justo después de actualizar | Reinicia el agente: sigue en marcha el servidor de la versión anterior. No hace falta restaurar ninguna copia |
| «perfil no encontrado» | El nombre de `--profile` no existe. Míralo en la app |
| El cliente no puede lanzar el comando | Comprueba que marks está en `/Applications/marks.app` |

## Actualizar y quitar

- **Tras actualizar marks, reinicia el agente.** Hasta entonces sigue en marcha el servidor de la versión anterior.
- **Antes de desinstalar marks, quítalo del agente:** `claude mcp remove --scope user marks`, `codex mcp remove marks`, o borra la entrada `marks` del fichero de Claude Desktop.

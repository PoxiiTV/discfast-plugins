# Eliminao para DiscFast

**Mensajes temporales:** lo que envías se borra solo cuando pasa el tiempo que eliges.
Es el plugin [Eliminao](https://github.com/PoxiiTV/Eliminao) de Vencord (v1.0.1) llevado
a un plugin WebAssembly de DiscFast.

## ⌨️ Cómo se usa

| | |
|---|---|
| ⏱️ **Reloj junto al compositor** | Abre el panel: tiempos rápidos, tiempo a medida (`45s`, `2h30m`, `5min`, `90`), ámbito (*Este chat*, *Este servidor* o *Global*; gana el más concreto), *Solo el siguiente mensaje*, *Desactivar* y la lista de pendientes del chat con *Cancelar* y *Borrar ya*. Con el modo activo el reloj se ilumina y muestra el tiempo al lado |
| ✍️ **`!t 30s hola`** | Envía *hola* y lo borra a los 30 s, sin tocar la configuración. `!t off hola` lo envía y no lo borra aunque el modo esté activo |
| 🖱️ **Clic derecho en un mensaje tuyo** | *Borrar dentro de…* (también para mensajes ya enviados), *Cancelar borrado* y *Borrar ya* |
| ⏳ **Cuenta atrás** | Una línea gris bajo cada mensaje pendiente: `⏳ se borra en 4:32` |
| ⌨️ **`Alt` + `T`** | Activa o desactiva el modo temporal del chat abierto con su último tiempo (se cambia en Ajustes › Atajos) |

Los tiempos van de **3 segundos** a **30 días**. Lo pendiente se guarda: si cierras DiscFast,
lo que caducó mientras tanto se borra al volver a abrirlo.

## ⚙️ Ajustes

**Tiempos rápidos** (`30s, 5m, 1h, 1d`), **Prefijo** (`!t`; vacío lo desactiva),
**Mostrar la cuenta atrás** y **Avisar al borrar** (un aviso «Mensaje eliminado» cada vez).

## 🔒 Permisos

| Permiso | Para qué |
|---|---|
| `storage` | Guardar los borrados pendientes y la configuración de cada chat |
| `messages.read` | Saber el id del mensaje que acabas de enviar y enterarse de cuándo se ha borrado |
| `messages.intercept` | Quitar el prefijo `!t 30s` antes de que salga el mensaje |
| `messages.send` | Borrar tus mensajes |
| `messages.send.background` | Borrar cuando llega la hora, sin que tú hagas nada en ese momento (ver abajo) |
| `servers.read` | Saber qué chat tienes abierto, para el reloj y el atajo |
| `keybinds` | El atajo *Activar/desactivar el modo temporal* |

**Por qué `messages.send.background`.** DiscFast solo deja borrar a un plugin durante los
5 segundos siguientes a un gesto tuyo (un clic en su menú, un mensaje enviado…). Un mensaje
temporal se borra minutos u horas después, cuando nadie está pulsando nada, y eso es justo lo
que cubre este permiso. Solo se usa para borrar **tus** mensajes programados, de uno en uno y
dentro del límite de 5 acciones cada 10 segundos que DiscFast impone a todos los plugins.

## ⚠️ Limitaciones

- *Cancelar borrado* sale en el menú de todos tus mensajes: el menú de DiscFast no puede
  saber cuáles tienen un borrado pendiente. En uno sin borrado, avisa y no hace nada.
- No hay botón al pasar el ratón por el mensaje: ese hueco no distingue tus mensajes de los ajenos.
- La cuenta atrás de la lista de pendientes del panel se actualiza al tocar algo, no cada segundo.
- Solo borra mientras DiscFast está abierto. Quien esté conectado puede leer el mensaje antes.

## 🔧 Compilar

Requiere Rust con `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`).

```sh
cargo test --target x86_64-pc-windows-msvc   # tests de src/logic.rs en el PC
cargo build --release                        # el destino wasm32 lo pone .cargo/config.toml
wasm-opt -Oz target/wasm32-unknown-unknown/release/eliminao.wasm -o plugin.wasm
```

Para que el módulo no lleve rutas de tu equipo, compila con
`RUSTFLAGS="--remap-path-prefix=<CARGO_HOME>/registry/src=/cargo/registry/src"`.
`src/logic.rs` es la lógica pura (tiempos, prefijo, ámbitos, cola); `src/plugin.rs` la une
con DiscFast y `src/view.rs` dibuja el reloj y los diálogos.

## 📜 Licencia

[GPL-3.0-or-later](LICENSE).
